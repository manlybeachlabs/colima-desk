// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! `castle_render --page <id|all> --world <w|all> --appearance light|dark|both --size 1280x800 --scale 2 --out tmp/snaps [--state <name>]`

use castle_render::{out_path, picture, save, Spec};
use castle_tokens::Appearance;
use desk_ui::{parse_appearance, parse_size, PageId};
use std::path::PathBuf;

const HELP: &str = "castle_render --page <id|menubar|update|all> --world <name|path|all> --appearance light|dark|both [--size 1280x800] [--scale 2] [--out tmp/snaps] [--state <name>] [--target <id>]";

struct Args {
    pages: Vec<PageId>,
    /// The tray's launcher panel too (`--page menubar`, and `--page all`): a window of its own size.
    panel: bool,
    /// The Software Update window (`--page update`).
    update: bool,
    worlds: Vec<String>,
    appearances: Vec<Appearance>,
    size: (u32, u32),
    scale: f32,
    out: PathBuf,
    state: Option<String>,
    target: Option<String>,
}

fn parse() -> Result<Args, String> {
    let (mut page, mut world, mut appearance) =
        ("all".to_string(), "busy-20".to_string(), "both".to_string());
    let (mut size, mut scale, mut out) =
        ("1280x800".to_string(), 2.0_f32, PathBuf::from("tmp/snaps"));
    let (mut state, mut target) = (None, None);
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut value = |name: &str| {
            it.next()
                .ok_or_else(|| format!("{name} needs a value\n{HELP}"))
        };
        match arg.as_str() {
            "--page" => page = value("--page")?,
            "--world" => world = value("--world")?,
            "--appearance" => appearance = value("--appearance")?,
            "--size" => size = value("--size")?,
            "--scale" => {
                scale = value("--scale")?
                    .parse()
                    .map_err(|_| "--scale is a number, like 2".to_string())?
            }
            "--out" => out = PathBuf::from(value("--out")?),
            "--state" => state = Some(value("--state")?),
            "--target" => target = Some(value("--target")?),
            "--help" | "-h" => {
                println!("{HELP}");
                std::process::exit(0);
            }
            other => return Err(format!("Unknown argument {other}\n{HELP}")),
        }
    }
    let update = page == castle_render::UPDATE_PAGE;
    let panel = page == "all" || page == castle_render::PANEL_PAGE;
    let pages = if update {
        vec![]
    } else if page == "all" {
        PageId::ALL.to_vec()
    } else if page == castle_render::PANEL_PAGE {
        vec![]
    } else {
        vec![PageId::from_id(&page).ok_or_else(|| {
            format!(
                "No page \"{page}\"; the pages are {}, {}",
                PageId::ALL.map(|p| p.id()).join(", "),
                castle_render::PANEL_PAGE
            )
        })?]
    };
    let worlds = if world == "all" {
        desk_fakes::WORLD_NAMES
            .iter()
            .map(|w| w.to_string())
            .collect()
    } else {
        vec![world]
    };
    let appearances = match appearance.as_str() {
        "both" => vec![Appearance::Light, Appearance::Dark],
        one => vec![parse_appearance(one)?],
    };
    Ok(Args {
        pages,
        panel,
        update,
        worlds,
        appearances,
        size: parse_size(&size)?,
        scale,
        out,
        state,
        target,
    })
}

fn main() {
    // `COLIMA_DESK_MACOS_MAJOR=14` draws the chrome of macOS 14/15 (the flat path), as the app's own switch does.
    if let Some(major) = std::env::var("COLIMA_DESK_MACOS_MAJOR")
        .ok()
        .and_then(|v| v.trim().parse::<u32>().ok())
        .filter(|v| (11..=99).contains(v))
    {
        castle_kit::system_look::set_macos_major(major);
    }
    let args = match parse() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("castle_render: {e}");
            std::process::exit(2);
        }
    };
    let mut failed = 0;
    let mut made = 0;
    // Every page, then the tray panel (a window of its own size, not the page size).
    let mut jobs: Vec<(PageId, bool)> = args.pages.iter().map(|p| (*p, false)).collect();
    if args.panel {
        jobs.push((PageId::Containers, true));
    }
    if args.update {
        jobs.push((PageId::Containers, false));
    }
    for (page, panel) in &jobs {
        for world in &args.worlds {
            for appearance in &args.appearances {
                let spec = Spec {
                    panel: *panel,
                    update: args.update,
                    page: *page,
                    world: world.clone(),
                    appearance: *appearance,
                    size: if args.update {
                        // every screen has the window of its own content (Sparkle's small windows), measured like the app does
                        let state = args.state.as_deref().unwrap_or("found");
                        match castle_render::update_size_for(state) {
                            Ok(size) => size,
                            Err(e) => {
                                failed += 1;
                                eprintln!("castle_render: update {state}: {e:#}");
                                continue;
                            }
                        }
                    } else if *panel {
                        castle_render::panel_size()
                    } else {
                        args.size
                    },
                    scale: args.scale,
                    state: args.state.clone(),
                    target: args.target.clone(),
                };
                let path = out_path(&args.out, &spec);
                match picture(&spec).and_then(|img| save(&img, &path).map(|_| img)) {
                    Ok(img) => {
                        made += 1;
                        println!("{}: {}x{} px", path.display(), img.width(), img.height());
                    }
                    Err(e) => {
                        failed += 1;
                        eprintln!("castle_render: {}: {e:#}", path.display());
                    }
                }
            }
        }
    }
    println!("{made} pictures, {failed} failed");
    if failed > 0 || made == 0 {
        std::process::exit(1);
    }
}
