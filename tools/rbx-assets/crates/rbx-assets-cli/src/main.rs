use std::process::ExitCode;

use clap::Parser;
use rbx_core::generated::{Drift, DRIFT_EXIT_CODE};

#[tokio::main]
async fn main() -> ExitCode {
    let cli = rbx_assets_cli::Cli::parse();
    match rbx_assets_cli::run(cli).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("Error: {err:?}");
            if err.chain().any(|cause| cause.is::<Drift>()) {
                ExitCode::from(DRIFT_EXIT_CODE)
            } else {
                ExitCode::FAILURE
            }
        }
    }
}
