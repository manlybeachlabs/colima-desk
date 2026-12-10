// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The skeleton's exit test (FND-008): the runner starts the app on busy-20, presses every sidebar item and finds its page;
//! a planted defect (an id that is not there) makes the runner fail; the picture tool draws every page, light and dark.
//!
//! On macOS the app opens its window and the runner presses through the in-app channel (no real input). On Linux the runner needs
//! `xdotool` and `Xvfb` (its own private display); without them the app tests print why and stop, since there is nothing to drive.
//! The pictures run on macOS, and on Linux when `COLIMA_DESK_PICTURES=1` (they need the GPU path of the machine).

use castle_xrun::run::{run, xdo_available, DriverChoice, Options};
use castle_xrun::scenario::parse;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, MutexGuard};

/// The flows start the app and a display; two at once race for the build and the display. One at a time.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner())
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// `target/<profile>` (the nearest folder above the test binary called debug or release; the build may sit deeper than `deps`).
fn profile_dir() -> PathBuf {
    let exe = std::env::current_exe().unwrap();
    exe.ancestors()
        .find(|d| {
            d.file_name()
                .is_some_and(|n| n == "debug" || n == "release")
        })
        .expect("the test binary is under target/debug or target/release")
        .to_path_buf()
}

fn cargo_build(args: &[&str]) {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let mut cmd = Command::new(cargo);
    cmd.current_dir(root())
        .args(["build", "-j", "4"])
        .args(args);
    if profile_dir().ends_with("release") {
        cmd.arg("--release");
    }
    assert!(
        cmd.status().unwrap().success(),
        "cargo build {args:?} failed"
    );
}

fn options() -> Option<Options> {
    if std::env::consts::OS == "linux" && !xdo_available() {
        eprintln!("skeleton flow not run: this Linux machine has no xdotool and Xvfb to drive the app with");
        return None;
    }
    cargo_build(&["-p", "colima_desk"]);
    Some(Options {
        bin: profile_dir().join("colima_desk"),
        driver: DriverChoice::Auto,
        render_bin: None,
    })
}

fn scenario(file: &str) -> castle_xrun::scenario::Scenario {
    let path = root().join("Scripts/ui/rs-flows").join(file);
    parse(&std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())))
        .unwrap()
}

#[test]
fn case_skel_07_the_skeleton_flow_presses_every_sidebar_item_and_finds_its_page() {
    let _one = serial();
    let Some(o) = options() else { return };
    let report = run(&scenario("skeleton.json"), &o).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(report.steps, 41);
}

#[test]
fn case_skel_08_a_planted_missing_id_makes_the_runner_fail_and_name_it() {
    let _one = serial();
    let Some(o) = options() else { return };
    let err = run(&scenario("skeleton-planted.json"), &o).unwrap_err();
    assert!(err.contains("sidebar.nonexistent"), "{err}");
    assert!(
        err.contains("ids on screen"),
        "the failure lists what is on screen: {err}"
    );
}

#[test]
fn case_skel_09_every_page_is_drawn_light_and_dark_and_none_is_blank() {
    let _one = serial();
    if std::env::consts::OS == "linux"
        && std::env::var("COLIMA_DESK_PICTURES").as_deref() != Ok("1")
    {
        eprintln!(
            "pictures not drawn: set COLIMA_DESK_PICTURES=1 on a Linux machine that can render"
        );
        return;
    }
    cargo_build(&["-p", "castle_render", "--features", "pictures"]);
    let o = Options {
        bin: profile_dir().join("colima_desk"),
        driver: DriverChoice::Channel,
        render_bin: Some(profile_dir().join("castle_render")),
    };
    run(&scenario("skeleton-pictures.json"), &o).unwrap_or_else(|e| panic!("{e}"));
}
