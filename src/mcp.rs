use zunder_mcp::{Effect, Kind, Param, Server, Tool};

const DIR: &[Param] = &[Param {
    name: "dir",
    kind: Kind::Positional,
    required: false,
}];

pub fn serve() -> std::io::Result<()> {
    Server {
        name: "gitignore-sync",
        version: gitignore_sync::VERSION,
        tools: &[
            Tool {
                name: "check_gitignore",
                description: "Check whether the managed .gitignore region is in sync",
                command: &["check"],
                params: DIR,
                effect: Effect::Local,
            },
            Tool {
                name: "list_stacks",
                description: "List available stacks and the repository's declared stacks",
                command: &["list"],
                params: DIR,
                effect: Effect::Local,
            },
        ],
    }
    .serve(std::io::stdin().lock(), std::io::stdout())
}
