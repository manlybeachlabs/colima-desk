// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! `colima_desk`: the Colima Desk app in Rust. See `--help`.

mod alerts;
mod app;
mod args;
mod env;
mod ids_socket;
mod live;
mod root;
mod single;
mod state;
mod tray_host;
mod updates;
mod watch;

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
    let spec = castle_render::Spec {
        page: args.page,
        world: args.world.clone(),
        appearance: args.appearance,
        size: args.size,
        scale: args.scale,
        state: args.state.clone(),
        target: args.target.clone(),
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
