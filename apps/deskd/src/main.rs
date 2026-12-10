//! `deskd serve --stdio`: the Colima Desk agent. Reads frames from stdin and writes them to stdout (see `docs/spec-agent.md`); anything
//! meant for a person goes to stderr, because stdout carries nothing but frames.

use desk_proto::{ServerInfo, PROTOCOL_VERSION};
use deskd::agent::HostAgent;
use deskd::env::services_from_environment;
use std::process::ExitCode;
use std::sync::Arc;

const USAGE: &str = "usage: deskd serve --stdio   serve the Colima Desk protocol on stdin and stdout (run it over ssh)\n       deskd --version";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["--version"] | ["version"] => {
            println!("deskd {} protocol {PROTOCOL_VERSION}", deskd::VERSION);
            ExitCode::SUCCESS
        }
        ["serve", "--stdio"] => serve(),
        ["--help"] | ["help"] | ["-h"] => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        [] => {
            eprintln!("deskd needs a command\n{USAGE}");
            ExitCode::from(2)
        }
        other => {
            eprintln!("deskd does not know \"{}\"\n{USAGE}", other.join(" "));
            ExitCode::from(2)
        }
    }
}

fn serve() -> ExitCode {
    let agent = Arc::new(HostAgent::new(services_from_environment()));
    let info = ServerInfo {
        name: "deskd".into(),
        version: deskd::VERSION.into(),
    };
    match desk_proto::serve(agent, info, std::io::stdin().lock(), std::io::stdout()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("deskd: the stream broke: {error}");
            ExitCode::from(1)
        }
    }
}
