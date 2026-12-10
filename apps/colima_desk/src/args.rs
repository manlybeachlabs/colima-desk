// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The command line of `colima_desk`.

use castle_tokens::Appearance;
use desk_ui::{parse_appearance, parse_size, PageId};
use std::path::PathBuf;

pub const HELP: &str = "colima_desk [--backend fake] [--world <name|path>] [--page <id>] [--target <id>] [--appearance light|dark] [--size 1280x800] [--shoot <file.png> [--scale n]]

  --backend fake      the only backend for now: a fake world, nothing real is touched
  --world             busy-20 (default), two-running, compose-3, k8s-on, all-stopped, empty, no-colima, error, busy-200, remote; or a path to a world file
  --page              the page to open on: containers, images, volumes, networks, pods, services, machines, connections, monitor, commands, settings, about, first_run
  --target            the target to start on (an id from the Connections page)
  --appearance        light or dark (default light)
  --size              window size in points, at least 900x600 (default 1280x800)
  --shoot <file.png>  draw one picture with no window and quit (needs a build with the pictures feature); --scale sets the pixel scale
environment: COLIMA_DESK_TEST_IDS=<unix socket path or tcp://127.0.0.1:port> starts the test driver";

#[derive(Debug, PartialEq)]
pub struct Args {
    pub world: String,
    pub page: PageId,
    pub target: Option<String>,
    pub appearance: Appearance,
    pub size: (u32, u32),
    pub shoot: Option<PathBuf>,
    pub scale: f32,
    pub state: Option<String>,
}

pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Option<Args>, String> {
    let mut a = Args {
        world: "busy-20".into(),
        page: PageId::Containers,
        target: None,
        appearance: Appearance::Light,
        size: (1280, 800),
        shoot: None,
        scale: 2.0,
        state: None,
    };
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        let mut value = |name: &str| it.next().ok_or_else(|| format!("{name} needs a value"));
        match arg.as_str() {
            "--backend" => {
                let b = value("--backend")?;
                if b != "fake" {
                    return Err(format!(
                        "The backend \"{b}\" does not exist yet; only fake does"
                    ));
                }
            }
            "--world" => a.world = value("--world")?,
            "--page" => {
                let p = value("--page")?;
                a.page = PageId::from_id(&p).ok_or_else(|| {
                    format!(
                        "No page \"{p}\"; the pages are {}",
                        PageId::ALL.map(|p| p.id()).join(", ")
                    )
                })?;
            }
            "--target" => a.target = Some(value("--target")?),
            "--appearance" => a.appearance = parse_appearance(&value("--appearance")?)?,
            "--size" => a.size = parse_size(&value("--size")?)?,
            "--shoot" => a.shoot = Some(PathBuf::from(value("--shoot")?)),
            "--scale" => {
                a.scale = value("--scale")?
                    .parse()
                    .map_err(|_| "--scale is a number, like 2".to_string())?
            }
            "--state" => a.state = Some(value("--state")?),
            "--help" | "-h" => return Ok(None),
            other => return Err(format!("Unknown argument {other}")),
        }
    }
    Ok(Some(a))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(a: &[&str]) -> Result<Option<Args>, String> {
        parse(a.iter().map(|s| s.to_string()))
    }

    #[test]
    fn defaults_are_busy_20_containers_1280x800() {
        let a = p(&[]).unwrap().unwrap();
        assert_eq!(
            (a.world.as_str(), a.page, a.size),
            ("busy-20", PageId::Containers, (1280, 800))
        );
    }

    #[test]
    fn every_flag_is_read() {
        let a = p(&[
            "--backend",
            "fake",
            "--world",
            "remote",
            "--page",
            "first_run",
            "--target",
            "x",
            "--appearance",
            "dark",
            "--size",
            "900x600",
            "--shoot",
            "a.png",
            "--scale",
            "1",
        ])
        .unwrap()
        .unwrap();
        assert_eq!(
            (a.world.as_str(), a.page, a.appearance, a.size, a.scale),
            (
                "remote",
                PageId::FirstRun,
                Appearance::Dark,
                (900, 600),
                1.0
            )
        );
        assert_eq!(a.target.as_deref(), Some("x"));
    }

    #[test]
    fn mistakes_are_named_in_words() {
        assert!(p(&["--page", "nope"]).unwrap_err().contains("No page"));
        assert!(p(&["--size", "800x500"])
            .unwrap_err()
            .contains("smallest window"));
        assert!(p(&["--backend", "real"])
            .unwrap_err()
            .contains("does not exist yet"));
        assert!(p(&["--world"]).unwrap_err().contains("needs a value"));
        assert!(p(&["--what"]).unwrap_err().contains("Unknown argument"));
    }
}
