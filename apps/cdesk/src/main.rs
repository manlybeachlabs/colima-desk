//! `cdesk`: Colima Desk on the command line, with --target. Internal tool: see docs/cdesk.md.

use std::io::IsTerminal;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    let mut out = std::io::stdout().lock();
    // Not locked for the whole run: the progress lines of a long action are printed from a thread of their own (`eprintln!`), and a lock held
    // here would stop it for ever while the command waits for it.
    let mut err = std::io::stderr();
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
