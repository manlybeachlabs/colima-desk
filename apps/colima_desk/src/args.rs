// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The command line of `colima_desk`.

use castle_tokens::Appearance;
use desk_ui::{parse_appearance, parse_size, PageId};
use std::path::PathBuf;

pub const HELP: &str = "colima_desk [--backend live|fake] [--world <name|path>] [--page <id>] [--target <id>] [--appearance light|dark] [--size 1280x800] [--shoot <file.png> [--scale n]]

  --backend live      (the default) your engines: the local Docker, Podman and Colima, and your saved SSH, TLS and Kubernetes connections
  --backend fake      a fake world, nothing real is touched; --world (or --shoot) alone means fake
  --world             with fake: busy-20 (default), two-running, compose-3, k8s-on, all-stopped, empty, no-colima, error, busy-200, remote; or a path to a world file
  --page              the page to open on: containers, images, volumes, networks, pods, services, machines, connections, monitor, commands, settings, about, first_run
  --target            the target to start on (an id from the Connections page)
  --appearance        light or dark (default light)
  --size              window size in points, at least 900x600 (default 1280x800)
  --shoot <file.png>  draw one picture with no window and quit (needs a build with the pictures feature); --scale sets the pixel scale
environment: COLIMA_DESK_TEST_IDS=<unix socket path> starts the test driver (mode 0600; a development build also takes tcp://127.0.0.1:port)
             COLIMA_DESK_CONFIG_DIR=<folder> keeps connections, settings and the saved target there (default ~/.config/colima-desk)
             COLIMA_DESK_UPDATE_FEED=<https address, 127.0.0.1 address or folder> sets the update feed (kept as the feed setting)
             DESK_SYSTEM_DOCKER_SOCKET=<path> is the system Docker socket to look for (default /var/run/docker.sock)";

/// Which engines the app runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendKind {
    /// The live clients of `desk_core`.
    Live,
    /// A fake world of `desk_fakes`.
    Fake,
}

#[derive(Debug, PartialEq)]
pub struct Args {
    pub backend: BackendKind,
    pub world: String,
    pub page: PageId,
    /// `--page` was given (the live app otherwise opens the first-run page when no engine was chosen yet).
    pub page_given: bool,
    pub target: Option<String>,
    pub appearance: Appearance,
    pub size: (u32, u32),
    pub shoot: Option<PathBuf>,
    pub scale: f32,
    pub state: Option<String>,
}

pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Option<Args>, String> {
    let mut backend = None;
    let mut world_given = false;
    let mut a = Args {
        backend: BackendKind::Live,
        world: "busy-20".into(),
        page: PageId::Containers,
        page_given: false,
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
                backend = Some(match value("--backend")?.as_str() {
                    "live" => BackendKind::Live,
                    "fake" => BackendKind::Fake,
                    b => {
                        return Err(format!(
                            "The backend \"{b}\" does not exist yet; the backends are live and fake"
                        ))
                    }
                });
            }
            "--world" => {
                a.world = value("--world")?;
                world_given = true;
            }
            "--page" => {
                let p = value("--page")?;
                a.page = PageId::from_id(&p).ok_or_else(|| {
                    format!(
                        "No page \"{p}\"; the pages are {}",
                        PageId::ALL.map(|p| p.id()).join(", ")
                    )
                })?;
                a.page_given = true;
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
    a.backend = match backend {
        Some(BackendKind::Live) if world_given => {
            return Err("--world is a fake world: use it with --backend fake".into())
        }
        Some(b) => b,
        // A world or a picture is the demo; nothing else asks for the fake backend by itself.
        None if world_given || a.shoot.is_some() => BackendKind::Fake,
        None => BackendKind::Live,
    };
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

    #[test]
    fn case_wire_80_no_flag_is_live_and_a_world_or_a_picture_means_fake() {
        assert_eq!(p(&[]).unwrap().unwrap().backend, BackendKind::Live);
        assert_eq!(
            p(&["--world", "busy-20"]).unwrap().unwrap().backend,
            BackendKind::Fake
        );
        assert_eq!(
            p(&["--shoot", "a.png"]).unwrap().unwrap().backend,
            BackendKind::Fake
        );
        assert_eq!(
            p(&["--backend", "fake", "--world", "busy-20"])
                .unwrap()
                .unwrap()
                .backend,
            BackendKind::Fake
        );
        assert_eq!(
            p(&["--backend", "live"]).unwrap().unwrap().backend,
            BackendKind::Live
        );
    }

    #[test]
    fn case_wire_81_a_world_on_the_live_backend_is_refused_in_words() {
        let e = p(&["--backend", "live", "--world", "busy-20"]).unwrap_err();
        assert!(e.contains("--world is a fake world"), "{e}");
    }

    #[test]
    fn case_wire_82_a_given_page_is_remembered() {
        assert!(!p(&[]).unwrap().unwrap().page_given);
        assert!(p(&["--page", "images"]).unwrap().unwrap().page_given);
    }
}
