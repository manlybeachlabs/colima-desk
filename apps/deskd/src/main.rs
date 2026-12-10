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
    let result = desk_proto::serve(agent, info, std::io::stdin().lock(), std::io::stdout());
    // The stream ended (the app left or the SSH session dropped). A long operation goes on: it was started for the app, which may come back
    // and read its state; the process ends when the last one does (or after the grace, `DESKD_OPS_GRACE_SECS`, four hours by default).
    let grace = std::env::var("DESKD_OPS_GRACE_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(4 * 60 * 60);
    if !deskd::ops::finish_running(std::time::Duration::from_secs(grace)) {
        eprintln!("deskd: an operation was still running after {grace} s; leaving it");
    }
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("deskd: the stream broke: {error}");
            ExitCode::from(1)
        }
    }
}
