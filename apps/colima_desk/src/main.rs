// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! `colima_desk`: the Colima Desk app in Rust. See `--help`.

use colima_desk::{args, root};

fn main() {
    let args = match args::parse(std::env::args().skip(1)) {
        Ok(Some(a)) => a,
        Ok(None) => {
            println!("{}", args::HELP);
            return;
        }
        Err(e) => {
            eprintln!("colima_desk: {e}\n\n{}", args::HELP);
            std::process::exit(2);
        }
    };
    if let Some(file) = args.shoot.clone() {
        shoot(&args, &file);
        return;
    }
    if let Err(e) = root::run(args) {
        eprintln!("colima_desk: {e}");
        std::process::exit(1);
    }
}

#[cfg(feature = "pictures")]
fn shoot(args: &args::Args, file: &std::path::Path) {
    colima_desk::symbols::install();
    let panel = std::env::var_os("COLIMA_DESK_SHOOT_PANEL").is_some();
    let spec = castle_render::Spec {
        page: args.page,
        world: args.world.clone(),
        appearance: args.appearance,
        // `COLIMA_DESK_SHOOT_PANEL=1` draws the tray's launcher panel (a window of its own size) instead of a page.
        size: if panel {
            castle_render::panel_size()
        } else {
            args.size
        },
        scale: args.scale,
        state: args.state.clone(),
        target: args.target.clone(),
        panel,
        update: false,
    };
    match castle_render::picture(&spec).and_then(|img| castle_render::save(&img, file).map(|_| img))
    {
        Ok(img) => println!("{}: {}x{} px", file.display(), img.width(), img.height()),
        Err(e) => {
            eprintln!("colima_desk: {e:#}");
            std::process::exit(1);
        }
    }
}

#[cfg(not(feature = "pictures"))]
fn shoot(_: &args::Args, _: &std::path::Path) {
    eprintln!("colima_desk: --shoot needs a build with the pictures feature: cargo run -p colima_desk --features pictures -- --shoot <file.png>");
    std::process::exit(2);
}
