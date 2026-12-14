// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! `colima_desk_demo`: Colima Desk on made-up engines, with scenarios to switch between. See `--help`.

fn main() {
    let args = match colima_desk_demo::parse(std::env::args().skip(1)) {
        Ok(Some(a)) => a,
        Ok(None) => return,
        Err(e) => {
            eprintln!("colima_desk_demo: {e}\n\n{}", colima_desk_demo::HELP);
            std::process::exit(2);
        }
    };
    if let Err(e) = colima_desk_demo::run(args) {
        eprintln!("colima_desk_demo: {e}");
        std::process::exit(1);
    }
}
