// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! What the app and the picture tool share: the world's name and summary, the window size and appearance flags, and the start-up of
//! the kit (fonts, icons, theme).

use castle_kit::{register_fonts, Theme};
use castle_tokens::Appearance;
use gpui::App;

/// The smallest window: 900x600 points.
pub const MIN_SIZE: (u32, u32) = (900, 600);

/// The fake world the pages show: its name and the one-line summary of what is in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorldInfo {
    pub name: String,
    pub summary: String,
}

/// `1280x800` as `(1280, 800)`; refuses a size under the minimum, in words.
pub fn parse_size(text: &str) -> Result<(u32, u32), String> {
    let bad = || format!("The size \"{text}\" is not like 1280x800");
    let (w, h) = text.split_once(['x', 'X']).ok_or_else(bad)?;
    let (w, h): (u32, u32) = (w.parse().map_err(|_| bad())?, h.parse().map_err(|_| bad())?);
    if w < MIN_SIZE.0 || h < MIN_SIZE.1 {
        return Err(format!(
            "The size {w}x{h} is under the smallest window, {}x{}",
            MIN_SIZE.0, MIN_SIZE.1
        ));
    }
    Ok((w, h))
}

pub fn parse_appearance(text: &str) -> Result<Appearance, String> {
    match text {
        "light" => Ok(Appearance::Light),
        "dark" => Ok(Appearance::Dark),
        other => Err(format!("The appearance \"{other}\" is not light or dark")),
    }
}

/// How a link the pages ask for is opened. The app sets one that goes through the desktop (`xdg-open`, or the portal in a sandbox);
/// without one (a picture, a test) GPUI's own opener is used.
#[derive(Clone)]
pub struct LinkOpener(pub std::rc::Rc<OpenLink>);

/// What opens a link: the desktop's opener, which says why it could not.
pub type OpenLink = dyn Fn(&str) -> Result<(), String>;

impl gpui::Global for LinkOpener {}

/// Opens `url` the way the app chose: its [`LinkOpener`] when there is one (a failure is said on the error output and the platform's
/// opener is tried), else the platform's.
pub fn open_link(cx: &mut App, url: &str) {
    let opener = cx.try_global::<LinkOpener>().cloned();
    match opener {
        Some(LinkOpener(open)) => {
            if let Err(why) = open(url) {
                eprintln!("colima_desk: {why}");
                cx.open_url(url);
            }
        }
        None => cx.open_url(url),
    }
}

/// Starts the kit in an app: the bundled fonts, the kit's own setup and the theme.
pub fn init(cx: &mut App, appearance: Appearance) -> Result<(), String> {
    register_fonts(cx).map_err(|e| format!("The bundled fonts did not load: {e:#}"))?;
    castle_kit::gpui_base::init(cx);
    // Tab and Shift+Tab move along the tab stops and turn the focus ring on (H7); the window's root wires the rest.
    castle_kit::keyboard_navigation::install(cx);
    cx.set_global(Theme::system(appearance));
    Ok(())
}
