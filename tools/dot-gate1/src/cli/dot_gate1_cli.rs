use super::dot_gate1_command::DotGate1Command;
use facet::Facet;
use figue as args;

#[derive(Facet)]
pub(crate) struct DotGate1Cli {
    #[facet(args::subcommand)]
    command: DotGate1Command,
    #[facet(flatten)]
    builtins: figue::FigueBuiltins,
}

impl DotGate1Cli {
    pub(crate) fn parse() -> Self {
        figue::Driver::new(
            figue::builder::<Self>()
                .expect("Gate 1 CLI schema is valid")
                .cli(|cli| cli.args_os(std::env::args_os().skip(1)).strict())
                .help(|help| help.version(env!("CARGO_PKG_VERSION")))
                .build(),
        )
        .run()
        .unwrap()
    }

    pub(crate) async fn invoke(self) -> eyre::Result<()> {
        match self.command {
            DotGate1Command::Run(args) => args.invoke().await,
            DotGate1Command::Wake(args) => args.invoke().await,
        }
    }
}
