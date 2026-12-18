// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! What the app and the picture tool share: the world's name and summary, the window size and appearance flags, and the start-up of
//! the kit (fonts, icons, theme).

use castle_kit::{register_fonts, Theme};
use castle_tokens::Appearance;
use gpui::{point, px, size, App, Bounds, Pixels, TitlebarOptions, WindowOptions};
use std::sync::Arc;

/// The app's identity on the desktop: the X11 `WM_CLASS`, the Wayland `app_id`, the name of the `.desktop` file
/// (`packaging/cx.castle.colima-desk.desktop`, whose `StartupWMClass` must be this) and of the icon in the icon theme. The dock, the
/// overview and Alt+Tab join the window to the launcher, the icon and the name by it (a test and `Scripts/package-linux.sh` keep the
/// three in step).
pub const APP_ID: &str = "cx.castle.colima-desk";
/// The name the desktop shows for the app, and the end of every window title.
pub const APP_NAME: &str = "Colima Desk";

/// The title of a window on `page` (a page's title, `None` for a window with none): "Containers — Colima Desk". GNOME and the Mac
/// show the page in the window's name; the app's name ends it, so the overview and Alt+Tab say whose window it is.
pub fn window_title(page: Option<&str>) -> String {
    match page {
        Some(page) if !page.is_empty() => format!("{page} — {APP_NAME}"),
        _ => APP_NAME.to_string(),
    }
}

/// The app icon as a bitmap, for X11 (`_NET_WM_ICON`), which shows it when no launcher file names one (an AppImage that is not
/// integrated, `cargo run`). Wayland and a packaged install take it from the icon theme by [`APP_ID`].
pub fn window_icon() -> Option<Arc<image::RgbaImage>> {
    const PNG: &[u8] =
        include_bytes!("../../../packaging/icons/hicolor/256x256/apps/cx.castle.colima-desk.png");
    image::load_from_memory_with_format(PNG, image::ImageFormat::Png)
        .ok()
        .map(|i| Arc::new(i.to_rgba8()))
}

/// The options of a main window: its size, the smallest size, the title and the app id and icon the desktop joins it to the launcher
/// by. The one place the main window's options are made (the app's first window, the tray's, Open in New Window).
pub fn main_window_options(bounds: Bounds<Pixels>, title: &str) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(gpui::WindowBounds::Windowed(bounds)),
        // The smallest window grows with the text (the same words need the same share of the room).
        window_min_size: Some(size(
            px(castle_tokens::scaled(MIN_SIZE.0 as f32).round()),
            px(castle_tokens::scaled(MIN_SIZE.1 as f32).round()),
        )),
        titlebar: Some(titlebar(title)),
        app_id: Some(APP_ID.to_string()),
        icon: window_icon(),
        ..Default::default()
    }
}

/// The options of a window of fixed size that is not the main window (Settings on the Mac: 650 x 640, no zoom, no resizing), with the
/// same transparent title bar and traffic lights as the main window.
pub fn fixed_window_options(bounds: Bounds<Pixels>, title: &str) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(gpui::WindowBounds::Windowed(bounds)),
        is_resizable: false,
        titlebar: Some(titlebar(title)),
        app_id: Some(APP_ID.to_string()),
        icon: window_icon(),
        ..Default::default()
    }
}

/// Where the Mac's traffic lights stand in the 52 pt band that the sidebar and the toolbar share (the Swift window's unified toolbar): the
/// first button's left edge, and the margin above and below the buttons (GPUI centres them in a bar of `2 * margin + button height`).
/// This is macOS 26's: Tahoe's larger window corner pushes the lights in to 20 pt.
pub const TRAFFIC_LIGHTS: (f32, f32) = (20.0, 19.0);

/// The first traffic light's left edge on macOS 14 and 15: the window corner is 10 pt there, and the lights of a unified toolbar start 13 pt
/// from the edge (Apple documents no number; this is where those systems put them, and it is what the Swift 0.2 window had on them). The band
/// is the same 52 pt, so the margin above and below does not change.
pub const TRAFFIC_LIGHTS_LEFT_BEFORE_26: f32 = 13.0;

/// The traffic lights' position for a window of macOS `major` (`None`: not a Mac or not said, which is Tahoe's).
pub fn traffic_lights_on(major: Option<u32>) -> (f32, f32) {
    match major {
        Some(m) if m < castle_kit::system_look::TAHOE => {
            (TRAFFIC_LIGHTS_LEFT_BEFORE_26, TRAFFIC_LIGHTS.1)
        }
        _ => TRAFFIC_LIGHTS,
    }
}

/// How far the lights moved in from Tahoe's place: what the round toggle that follows them moves by too (the gap between them stays).
pub fn traffic_lights_shift(major: Option<u32>) -> f32 {
    TRAFFIC_LIGHTS.0 - traffic_lights_on(major).0
}

/// The title bar. Linux and Windows keep the system's, with the title in it. The Mac draws no title bar of its own: the content runs up
/// under a transparent one, the sidebar's and toolbar's band (52 pt) holds the three traffic-light buttons at the left, and the title
/// stays only as the window's name in the Window menu and Mission Control (the Swift window is the same).
fn titlebar(title: &str) -> TitlebarOptions {
    let mac = castle_kit::key_chord::Platform::current().is_mac();
    TitlebarOptions {
        title: Some(title.to_string().into()),
        appears_transparent: mac,
        traffic_light_position: mac.then(|| {
            let (x, y) = traffic_lights_on(castle_kit::system_look::macos_major());
            point(px(x), px(y))
        }),
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;

    /// O5 of the owner's first test: the window has a title, and the id the desktop joins it to the launcher by is the `.desktop`
    /// file's `StartupWMClass` and name.
    #[test]
    fn case_shell_97_the_main_window_has_a_title_and_the_app_id_of_the_desktop_file() {
        let options = main_window_options(
            Bounds::new(gpui::point(px(0.0), px(0.0)), size(px(1040.0), px(680.0))),
            &window_title(Some("Containers")),
        );
        assert_eq!(options.app_id.as_deref(), Some("cx.castle.colima-desk"));
        assert_eq!(
            options.titlebar.and_then(|t| t.title).as_deref(),
            Some("Containers — Colima Desk")
        );
        assert_eq!(options.window_min_size, Some(size(px(900.0), px(600.0))));
        let icon = options.icon.expect("the icon decodes");
        assert_eq!((icon.width(), icon.height()), (256, 256));
        assert_eq!(window_title(None), "Colima Desk");
        assert_eq!(window_title(Some("")), "Colima Desk");

        // The desktop file is named by the id and says the same in StartupWMClass (Scripts/package-linux.sh checks it again).
        let desktop = include_str!("../../../packaging/cx.castle.colima-desk.desktop");
        assert!(desktop
            .lines()
            .any(|l| l == format!("StartupWMClass={APP_ID}")));
        assert!(desktop.lines().any(|l| l == format!("Icon={APP_ID}")));
        assert!(desktop.lines().any(|l| l == format!("Name={APP_NAME}")));
    }

    /// macOS 26 and later (and a system that is not a Mac, or not said) keep the lights where they were; 14 and 15 move them in to 13 pt
    /// and the toggle after them by the same distance.
    #[test]
    fn case_shell_121_the_traffic_lights_move_in_only_before_macos_26() {
        for major in [None, Some(26), Some(27)] {
            assert_eq!(traffic_lights_on(major), (20.0, 19.0), "{major:?}");
            assert_eq!(traffic_lights_shift(major), 0.0, "{major:?}");
        }
        for major in [14, 15] {
            assert_eq!(traffic_lights_on(Some(major)), (13.0, 19.0));
            assert_eq!(traffic_lights_shift(Some(major)), 7.0);
        }
    }
}
