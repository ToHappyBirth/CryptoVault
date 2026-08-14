mod cli;
mod commands {
    pub mod decrypt;
    pub mod encrypt;
    pub mod list;
    pub mod recover;
    pub mod verify;
}
mod ui;

use clap::Parser;
use cli::{Cli, Commands};

fn main() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .build()
        .expect("tokio runtime");
    rt.block_on(async {
        let cli = Cli::parse();

    match &cli.command {
        Commands::Encrypt {
            input,
            output,
            delete_source,
            no_backup,
            compression,
            exclude,
            password,
            yes,
        } => {
            commands::encrypt::run(
                &cli,
                input,
                output.as_deref(),
                *delete_source,
                *no_backup,
                *compression,
                exclude,
                password.as_deref(),
                *yes,
            )
            .await;
        }
        Commands::Decrypt {
            input,
            output,
            extract,
            keep_encrypted,
            password,
            yes,
        } => {
            commands::decrypt::run(
                input,
                output.as_deref(),
                extract,
                *keep_encrypted,
                password.as_deref(),
                *yes,
            )
            .await;
        }
        Commands::List { input, password } => {
            commands::list::run(input, password.as_deref());
        }
        Commands::Verify { input } => {
            commands::verify::run(input);
        }
        Commands::Recover { path } => {
            commands::recover::run(path);
        }
    }
    });
}
