//! `cdesk`: Colima Desk on the command line, with --target. Internal tool: see docs/cdesk.md.

use std::io::{IsTerminal, Write};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    let mut out = std::io::stdout().lock();
    let mut err = std::io::stderr().lock();
    let mut io = cdesk::Io {
        out: &mut out,
        err: &mut err,
        input: &mut input,
        interactive: std::io::stdin().is_terminal(),
        forward_stdin: true,
    };
    let code = cdesk::run(&args, &mut io, &|world| cdesk::wiring::make(world));
    let _ = io.out.flush();
    let _ = io.err.flush();
    std::process::exit(code);
}
