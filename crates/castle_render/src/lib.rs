// Colima Desk's own: written for the v0.3 Rust app (MIT); the method is Blitz's `shoot.rs` and `headless.rs` (render_to_image).
//! `castle_render`: the headless picture tool. Draws any page of Colima Desk, in any fake world and appearance, to a PNG with no
//! window (GPUI's `Window::render_to_image`), and fails on a picture that is one flat colour.
//!
//! ```text
//! cargo run -p castle_render --features pictures -- --page all --world busy-20 --appearance both --size 1280x800 --scale 2 --out tmp/snaps
//! → tmp/snaps/<page>/<world>-<light|dark>-<w>x<h>.png
//! cargo run -p castle_render --features pictures -- --page images --state pull-sheet --world busy-20 --appearance light
//! → tmp/snaps/images.pull-sheet/busy-20-light-1280x800.png      (the page's named state, as its `STATES` lists it)
//! ```
//!
//! The names and the folder layout follow the Swift reference pictures (`refs/swift-0.2.3`), so the sheet can put them side by side.

use castle_tokens::Appearance;
use desk_ui::PageId;
use std::path::{Path, PathBuf};

#[cfg(feature = "pictures")]
mod shoot;
#[cfg(feature = "pictures")]
pub use shoot::{looks_drawn, picture, save};

/// One picture to make.
#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    pub page: PageId,
    /// A world name (`busy-20`) or the path of a world file.
    pub world: String,
    pub appearance: Appearance,
    /// Window size in points.
    pub size: (u32, u32),
    pub scale: f32,
    /// A named state of the page (its `STATES`), drawn with its sheet or menu open.
    pub state: Option<String>,
    /// The target to start on (an id as `--target` takes it).
    pub target: Option<String>,
}

pub fn appearance_name(a: Appearance) -> &'static str {
    if a.is_dark() {
        "dark"
    } else {
        "light"
    }
}

/// The world's file stem for a name or a path (`fixtures/worlds/busy-20.json` → `busy-20`).
pub fn world_label(world: &str) -> String {
    Path::new(world)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| world.to_string())
}

/// Where the picture goes: `<out>/<page>/<world>-<appearance>-<w>x<h>.png`, or `<out>/<page>.<state>/…` for a named state.
pub fn out_path(out: &Path, spec: &Spec) -> PathBuf {
    let folder = match &spec.state {
        Some(state) => format!("{}.{}", spec.page.id(), state),
        None => spec.page.id().to_string(),
    };
    out.join(folder).join(format!(
        "{}-{}-{}x{}.png",
        world_label(&spec.world),
        appearance_name(spec.appearance),
        spec.size.0,
        spec.size.1
    ))
}

/// Checks `--state` against the page's registered states, in words.
pub fn check_state(page: PageId, state: &str) -> Result<(), String> {
    let states = desk_ui::entry(page).states;
    if states.contains(&state) || desk_ui::shell::STATES.contains(&state) {
        Ok(())
    } else if states.is_empty() {
        Err(format!(
            "The {} page has no named states yet (its page job registers them in STATES)",
            page.id()
        ))
    } else {
        Err(format!(
            "The {} page has no state \"{state}\"; its states are {}",
            page.id(),
            states.join(", ")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(state: Option<&str>) -> Spec {
        Spec {
            page: PageId::Volumes,
            world: "busy-20".into(),
            appearance: Appearance::Dark,
            size: (1280, 800),
            scale: 2.0,
            state: state.map(String::from),
            target: None,
        }
    }

    #[test]
    fn a_picture_goes_where_the_sheet_looks_for_it() {
        let out = Path::new("tmp/snaps");
        assert_eq!(
            out_path(out, &spec(None)),
            Path::new("tmp/snaps/volumes/busy-20-dark-1280x800.png")
        );
        assert_eq!(
            out_path(out, &spec(Some("confirm-prune"))),
            Path::new("tmp/snaps/volumes.confirm-prune/busy-20-dark-1280x800.png")
        );
    }

    #[test]
    fn a_world_path_is_named_by_its_file() {
        assert_eq!(world_label("fixtures/worlds/remote.json"), "remote");
        assert_eq!(world_label("busy-20"), "busy-20");
    }

    #[test]
    fn a_state_a_page_does_not_have_is_refused_in_words() {
        // Pages gain states as their jobs land, so the test takes whichever page it finds in each case.
        let named = PageId::ALL
            .iter()
            .copied()
            .find(|p| !desk_ui::entry(*p).states.is_empty());
        if let Some(page) = named {
            let e = check_state(page, "no-such-state").unwrap_err();
            assert!(
                e.contains("has no state \"no-such-state\"; its states are"),
                "{e}"
            );
        }
        let bare = PageId::ALL
            .iter()
            .copied()
            .find(|p| desk_ui::entry(*p).states.is_empty());
        if let Some(page) = bare {
            let e = check_state(page, "no-such-state").unwrap_err();
            assert!(e.contains("no named states yet"), "{e}");
        }
    }
}
