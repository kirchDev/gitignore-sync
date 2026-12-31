use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::process::ExitCode;

mod mcp;
use clap::Subcommand;
use gitignore_sync::commands::{self, Format, Outcome, stacks::Mode};
use gitignore_sync::io::repo_dir;
use gitignore_sync::{VERSION, ui};
use zunder::{
    App, Globals, Outcome as Response,
    output::{self, Schema},
};

#[derive(Subcommand)]
enum Command {
    /// Serve read-only tools over MCP on stdin and stdout
    Mcp,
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
    },
    /// Update gitignore-sync the way it was installed — never with sudo
    SelfUpdate {
        /// Only report whether a newer version exists (exit 1 when outdated); changes no install, only refreshes the update notice's cache. --json and --format imply it
        #[arg(long)]
        check: bool,
        /// Print the update command for this install, without going online
        #[arg(long)]
        print: bool,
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
    },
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

    // Keep package-manager exit codes outside App's fixed result codes.
    let mut forwarded = None;
    let mut app = App::new("gitignore-sync", VERSION, |command, globals| {
        handle(command, globals, &mut forwarded)
    })
    .short_version();
    for name in ["audit", "info", "self-update"] {
        app = app.format(name, "yaml").legacy_json(name, Schema::Legacy);
    }
    let status = app.run_from(args, std::io::stdout(), std::io::stderr());
    forwarded.unwrap_or(status)
}

fn handle(command: Command, globals: &Globals, forwarded: &mut Option<ExitCode>) -> Response {
    let name = match &command {
        Command::Check { .. } => "check",
        Command::List { .. } => "list",
        Command::Audit { .. } => "audit",
        Command::Info { .. } => "info",
        Command::SelfUpdate { .. } => "self-update",
        _ if globals.format != "human" => {
            return Response::Error("This command does not produce reports.\n".into());
        }
        _ => "",
    };
    let format = match globals.schema {
        Some(Schema::V1) => Some(Format::V1(name)),
        Some(Schema::Legacy) => Some(Format::Json),
        None if globals.format == "yaml" => Some(Format::Yaml),
        None => None,
    };
    if globals.no_input || format.is_some() {
        commands::prompt::disable();
    }
    ui::configure(globals);
    let notice = format.is_none()
        && !globals.quiet
        && !globals.no_input
        && !matches!(
            command,
            Command::Mcp | Command::SelfUpdate { .. } | Command::RefreshUpdateCheck
        );
    let result = match dispatch(command, format) {
        Ok(0) => Response::Success(String::new()),
        Ok(code) => {
            *forwarded = Some(ExitCode::from(u8::try_from(code).unwrap_or(1)));
            Response::Finding(String::new())
        }
        Err(failure) if globals.schema == Some(Schema::V1) => {
            let error = output::Diagnostic::new(
                "gitignore_sync.failed",
                failure.0,
                "Check the command arguments and repository.",
            );
            match output::envelope::<()>(name, Err(error)) {
                Ok(bytes) => ui::print(std::str::from_utf8(&bytes).expect("JSON is UTF-8")),
                Err(error) => ui::error(&error.message),
            }
            Response::Error(String::new())
        }
        Err(failure) => {
            ui::error(&failure.0);
            Response::Finding(String::new())
        }
    };
    if notice {
        gitignore_sync::update_notice::after_run(commands::info::build_flags);
    }
    result
}

/// Every repository path passes [`repo_dir`] before its command runs.
fn dispatch(command: Command, format: Option<Format>) -> Outcome {
    match command {
        Command::Mcp => {
            mcp::serve()?;
            Ok(0)
        }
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
        Command::Check { dir, recursive } if format.is_some() => {
            commands::check::machine(&repo_dir(&dir)?, recursive)
        }
        Command::List { dir } if format.is_some() => commands::list::machine(&repo_dir(&dir)?),
        Command::Check { dir, recursive } => commands::check::run(&repo_dir(&dir)?, recursive),
        Command::List { dir } => commands::list::run(&repo_dir(&dir)?),
        Command::Audit {
            dirs,
            min_files,
            recursive,
            include_stubs,
        } => commands::audit::run(commands::audit::Args {
            dirs: &dirs
                .iter()
                .map(|d| repo_dir(d))
                .collect::<Result<Vec<_>, _>>()?,
            min_files: &min_files,
            recursive,
            include_stubs,
            format,
        }),
        Command::SelfUpdate { print: true, .. } if matches!(format, Some(Format::V1(_))) => {
            Err("--print cannot produce a v1 report".into())
        }
        Command::SelfUpdate {
            check,
            print,
            yes,
            force,
        } => commands::self_update::run(&commands::self_update::Options {
            check,
            print,
            format,
            yes,
            force,
        }),
        Command::Info { dir } => commands::info::run(&repo_dir(&dir)?, format),
        Command::RefreshUpdateCheck => {
            gitignore_sync::update_notice::refresh(commands::info::build_flags);
            Ok(0)
        }
    }
}
