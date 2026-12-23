#![allow(
    dead_code,
    clippy::large_enum_variant,
    clippy::too_many_arguments,
    clippy::type_complexity
)]

mod batch;
mod cache;
mod cli;
mod diag;
mod engine;
mod fsutil;
mod source;
mod syntax;

use std::process::ExitCode;

fn main() -> ExitCode {
    std::panic::set_hook(Box::new(|_| {}));
    let action = match cli::parse_env() {
        Ok(action) => action,
        Err(message) => {
            eprintln!("error: {message}");
            return ExitCode::from(diag::ExitStatus::Usage as u8);
        }
    };
    let status = match action {
        cli::Action::Render(request) => batch::run_render(&request),
        cli::Action::Build(request) => batch::run_build(&request),
    };
    ExitCode::from(status as u8)
}
