use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use gitignore_sync::commands::{self, Format, Outcome, stacks::Mode};
use gitignore_sync::io::repo_dir;
use gitignore_sync::{VERSION, ui};

#[derive(Parser)]
#[command(
    name = "gitignore-sync",
    about = "Keep a repo's .gitignore maintained: curated blocks in a managed region, re-rendered on demand",
    disable_version_flag = true
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Fingerprint the repo, confirm the stacks in a prompt and write the managed region
    Init {
        /// Repository directory
        #[arg(default_value = ".")]
        dir: OsString,
        /// Comma-separated stacks; skips the prompt
        #[arg(long, value_parser = Lossy)]
        stacks: Option<String>,
        /// Take what the committed files prove, without asking
        #[arg(short, long)]
        yes: bool,
        /// Print the result instead of writing it
        #[arg(long)]
        dry_run: bool,
        /// Replace an existing header instead of refusing
        #[arg(long)]
        force: bool,
    },
    /// Tick stacks on and off in a prompt, then re-render
    Edit {
        /// Repository directory
        #[arg(default_value = ".")]
        dir: OsString,
        /// Print the result instead of writing it
        #[arg(long)]
        dry_run: bool,
    },
    /// Add stacks to the header and re-render
    Add(StackArgs),
    /// Remove stacks from the header and re-render
    #[command(visible_alias = "rm")]
    Remove(StackArgs),
    /// Read the header, re-render the managed blocks from it. Detects nothing.
    Sync {
        /// Repository directory
        #[arg(default_value = ".")]
        dir: OsString,
        /// Additionally propose header changes from the tree — never applies them
        #[arg(long)]
        detect: bool,
        /// Print the result instead of writing it
        #[arg(long)]
        dry_run: bool,
    },
    /// Dry run for CI: report drift and duplicates, exit non-zero on deviation
    Check {
        /// Repository directory
        #[arg(default_value = ".")]
        dir: OsString,
        /// Also check managed regions below this directory, skipping build and dependency output
        #[arg(short, long)]
        recursive: bool,
    },
    /// List the stacks this binary ships and which the repo declares
    #[command(visible_alias = "ls")]
    List {
        /// Repository directory
        #[arg(default_value = ".")]
        dir: OsString,
    },
    /// Measure how much of one or more repos the curated stacks already cover
    Audit {
        /// Repository directories
        #[arg(default_value = ".")]
        dirs: Vec<OsString>,
        /// Only list leftovers carried by at least this many files
        #[arg(long, default_value = "1", value_parser = Lossy)]
        min_files: String,
        /// Also measure .gitignore files below each directory, skipping build and dependency output
        #[arg(short, long)]
        recursive: bool,
        /// Measure framework stubs too, instead of listing them as skipped
        #[arg(long)]
        include_stubs: bool,
        #[command(flatten)]
        machine: Machine,
    },
    /// Update gitignore-sync the way it was installed — never with sudo
    SelfUpdate {
        /// Only report whether a newer version exists (exit 1 when outdated); changes no install, only refreshes the update notice's cache. --json and --format imply it
        #[arg(long)]
        check: bool,
        /// Print the update command for this install, without going online
        #[arg(long)]
        print: bool,
        #[command(flatten)]
        machine: Machine,
        /// Update without asking; under npm, pnpm, yarn or bun, stay with that manager
        #[arg(short, long)]
        yes: bool,
        /// Install the latest release even if it is not newer than this one (only a valid release version)
        #[arg(long)]
        force: bool,
    },
    /// The background refresh of the update notice's cache
    #[command(name = "__refresh-update-check", hide = true)]
    RefreshUpdateCheck,
    /// Describe this installation: version, how it was built, and the repo it sees
    Info {
        /// Repository directory
        #[arg(default_value = ".")]
        dir: OsString,
        #[command(flatten)]
        machine: Machine,
    },
}

/// `--format json|yaml`, and `--json` as its short form.
#[derive(clap::Args)]
struct Machine {
    /// Emit a machine-readable report in this format
    #[arg(long, value_enum, value_name = "FORMAT")]
    format: Option<Format>,
    /// Emit a machine-readable JSON report, the same as --format json
    #[arg(long)]
    json: bool,
}

impl Machine {
    /// The format asked for, if any. `--json` with `--format yaml` asks for
    /// two things at once: a usage error, as clap reports them.
    fn format(&self) -> Option<Format> {
        match (self.json, self.format) {
            (true, Some(Format::Yaml)) => {
                use clap::CommandFactory;
                Cli::command()
                    .error(
                        clap::error::ErrorKind::ArgumentConflict,
                        "--json is short for --format json and contradicts --format yaml",
                    )
                    .exit()
            }
            (true, _) => Some(Format::Json),
            (false, format) => format,
        }
    }

    fn wanted(&self) -> bool {
        self.json || self.format.is_some()
    }
}

#[derive(clap::Args)]
struct StackArgs {
    /// One or more stack names
    #[arg(required = true, value_parser = Lossy)]
    stacks: Vec<String>,
    /// Repository directory
    #[arg(long, default_value = ".")]
    dir: OsString,
    /// Print the result instead of writing it
    #[arg(long)]
    dry_run: bool,
}

/// An argument that names no path, decoded as Node decoded argv: invalid
/// bytes become U+FFFD. A repository path is an `OsString` instead, checked
/// by [`repo_dir`], because a lossy spelling would name another directory.
#[derive(Clone)]
struct Lossy;

impl clap::builder::TypedValueParser for Lossy {
    type Value = String;

    fn parse_ref(
        &self,
        _: &clap::Command,
        _: Option<&clap::Arg>,
        value: &OsStr,
    ) -> Result<String, clap::Error> {
        Ok(value.to_string_lossy().into_owned())
    }
}

fn main() -> ExitCode {
    let code = run();
    // An output error turns any result into a failure: a gate whose report
    // could not be written must not pass.
    if let Some(message) = ui::write_error() {
        let _ = writeln!(std::io::stderr(), "✖ {message}");
        return ExitCode::FAILURE;
    }
    code
}

fn run() -> ExitCode {
    // Raw, not `args()`, which would panic on invalid bytes: each argument
    // is decoded by what it names (`Lossy`, `repo_dir`).
    let args: Vec<OsString> = std::env::args_os().collect();

    // A standalone version flag skips command parsing and the update notice.
    if matches!(&args[1..], [flag] if flag == "--version" || flag == "-V" || flag == "-v") {
        ui::log_version(VERSION);
        return ExitCode::SUCCESS;
    }

    let command = Cli::parse_from(&args).command;
    // Machine output, in any format, and self-update's own report carry no
    // notice.
    let notice = match &command {
        Command::SelfUpdate { .. } | Command::RefreshUpdateCheck => false,
        Command::Audit { machine, .. } | Command::Info { machine, .. } => !machine.wanted(),
        _ => true,
    };
    let outcome = dispatch(command);
    // The command's own result, its error included, comes first; the
    // notice follows it.
    let code = match outcome {
        Ok(0) => ExitCode::SUCCESS,
        Ok(code) => ExitCode::from(u8::try_from(code).unwrap_or(1)),
        Err(failure) => {
            ui::error(&failure.0);
            ExitCode::FAILURE
        }
    };
    if notice {
        gitignore_sync::update_notice::after_run(commands::info::build_flags);
    }
    code
}

/// Every repository path passes [`repo_dir`] before its command runs.
fn dispatch(command: Command) -> Outcome {
    match command {
        Command::Init {
            dir,
            stacks,
            yes,
            dry_run,
            force,
        } => commands::init::run(commands::init::Args {
            dir: &repo_dir(&dir)?,
            stacks: stacks.as_deref(),
            yes,
            dry_run,
            force,
        }),
        Command::Edit { dir, dry_run } => commands::edit::run(&repo_dir(&dir)?, dry_run),
        Command::Add(a) => {
            commands::stacks::run(Mode::Add, &a.stacks, &repo_dir(&a.dir)?, a.dry_run)
        }
        Command::Remove(a) => {
            commands::stacks::run(Mode::Remove, &a.stacks, &repo_dir(&a.dir)?, a.dry_run)
        }
        Command::Sync {
            dir,
            detect,
            dry_run,
        } => commands::sync::run(&repo_dir(&dir)?, detect, dry_run),
        Command::Check { dir, recursive } => commands::check::run(&repo_dir(&dir)?, recursive),
        Command::List { dir } => commands::list::run(&repo_dir(&dir)?),
        Command::Audit {
            dirs,
            min_files,
            recursive,
            include_stubs,
            machine,
        } => commands::audit::run(commands::audit::Args {
            dirs: &dirs
                .iter()
                .map(|d| repo_dir(d))
                .collect::<Result<Vec<_>, _>>()?,
            min_files: &min_files,
            recursive,
            include_stubs,
            format: machine.format(),
        }),
        Command::SelfUpdate {
            check,
            print,
            machine,
            yes,
            force,
        } => commands::self_update::run(&commands::self_update::Options {
            check,
            print,
            format: machine.format(),
            yes,
            force,
        }),
        Command::Info { dir, machine } => commands::info::run(&repo_dir(&dir)?, machine.format()),
        Command::RefreshUpdateCheck => {
            gitignore_sync::update_notice::refresh(commands::info::build_flags);
            Ok(0)
        }
    }
}
