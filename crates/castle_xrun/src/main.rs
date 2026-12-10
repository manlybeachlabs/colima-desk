// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! `castle_xrun run <scenario.json>... [--bin <colima_desk>] [--driver auto|channel|xdo]`

use castle_xrun::run::{run, DriverChoice, Options};
use castle_xrun::scenario::parse;
use std::path::PathBuf;

const HELP: &str = "castle_xrun run <scenario.json>... [--bin <path to colima_desk>] [--driver auto|channel|xdo] [--render-bin <castle_render>]";

fn main() {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some("run") {
        eprintln!("{HELP}");
        std::process::exit(2);
    }
    let me = std::env::current_exe().unwrap_or_default();
    let mut o = Options {
        bin: me.with_file_name("colima_desk"),
        driver: DriverChoice::Auto,
        render_bin: None,
    };
    let mut files = Vec::new();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--bin" => o.bin = PathBuf::from(args.next().unwrap_or_default()),
            "--render-bin" => o.render_bin = args.next().map(PathBuf::from),
            "--driver" => {
                o.driver = match args.next().as_deref() {
                    Some("auto") => DriverChoice::Auto,
                    Some("channel") => DriverChoice::Channel,
                    Some("xdo") => DriverChoice::Xdo,
                    other => {
                        eprintln!("castle_xrun: --driver is auto, channel or xdo, not {other:?}");
                        std::process::exit(2);
                    }
                }
            }
            f => files.push(f.to_string()),
        }
    }
    if files.is_empty() {
        eprintln!("{HELP}");
        std::process::exit(2);
    }
    let mut failed = 0;
    for f in &files {
        let result = std::fs::read_to_string(f)
            .map_err(|e| format!("{f}: {e}"))
            .and_then(|t| parse(&t).map_err(|e| format!("{f}: {e}")))
            .and_then(|s| run(&s, &o));
        match result {
            Ok(r) => println!("PASS {} ({} steps, {} driver)", r.name, r.steps, r.driver),
            Err(e) => {
                failed += 1;
                println!("FAIL {e}");
            }
        }
    }
    std::process::exit(if failed > 0 { 1 } else { 0 });
}
