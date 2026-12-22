//! `nwasabi-cli` — command-line tool to test the emulator (cargo feature `cli`).
//!
//! Unlike `nwasabi`, the emulator core is compiled into this binary and
//! runs natively on the host machine, without a browser. The `--json` outputs are
//! deterministic: the same run always gives the same bytes.

mod commands;
mod options;

use clap::Parser;

use options::{Cli, Command};

fn main() {
    let cli = Cli::parse();
    let outcome = match cli.command {
        Command::Run(args) => commands::run(args),
        Command::Inspect(args) => commands::inspect(args),
        Command::Link(args) => commands::link_cmd(args),
        Command::Fs(args) => commands::fs_cmd(args),
        Command::Survey(args) => commands::survey(args),
        Command::Session(args) => commands::session(args),
        Command::Keys(args) => commands::keys(args),
        Command::Flash(args) => commands::flash_cmd(args),
        Command::Replay(args) => commands::replay_cmd(args),
        Command::Check(args) => commands::check_cmd(args),
    };
    match outcome {
        Ok(code) => std::process::exit(code),
        Err(message) => {
            eprintln!("error: {message}");
            std::process::exit(1);
        }
    }
}
