// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! The files the kit carries inside its binary: fonts (Inter, JetBrains Mono: OFL-1.1) and icons (Lucide, ISC, and plain SVGs of our own).
//! Embedded, so the same build runs on macOS, Windows and Linux without a folder of assets next to it.

use anyhow::Result;
use gpui::{App, AssetSource, SharedString};
use std::borrow::Cow;

const FONT_FILES: &[&[u8]] = &[
    include_bytes!("../assets/fonts/Inter-Regular.ttf"),
    include_bytes!("../assets/fonts/Inter-Medium.ttf"),
    include_bytes!("../assets/fonts/Inter-SemiBold.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"),
];

// One line per file of `assets/icons/`; the test `every_icon_file_is_embedded` fails when a file is missing here.
const ICON_FILES: &[(&str, &[u8])] = &[
    (
        "icons/a-arrow-down.svg",
        include_bytes!("../assets/icons/a-arrow-down.svg"),
    ),
    (
        "icons/a-arrow-up.svg",
        include_bytes!("../assets/icons/a-arrow-up.svg"),
    ),
    (
        "icons/clipboard.svg",
        include_bytes!("../assets/icons/clipboard.svg"),
    ),
    (
        "icons/eraser.svg",
        include_bytes!("../assets/icons/eraser.svg"),
    ),
    (
        "icons/archive.svg",
        include_bytes!("../assets/icons/archive.svg"),
    ),
    (
        "icons/arrow-down.svg",
        include_bytes!("../assets/icons/arrow-down.svg"),
    ),
    (
        "icons/arrow-down-to-line.svg",
        include_bytes!("../assets/icons/arrow-down-to-line.svg"),
    ),
    (
        "icons/download.svg",
        include_bytes!("../assets/icons/download.svg"),
    ),
    (
        "icons/pause.svg",
        include_bytes!("../assets/icons/pause.svg"),
    ),
    (
        "icons/arrow-left.svg",
        include_bytes!("../assets/icons/arrow-left.svg"),
    ),
    (
        "icons/arrow-right.svg",
        include_bytes!("../assets/icons/arrow-right.svg"),
    ),
    (
        "icons/arrow-up-bold.svg",
        include_bytes!("../assets/icons/arrow-up-bold.svg"),
    ),
    (
        "icons/arrow-up-right.svg",
        include_bytes!("../assets/icons/arrow-up-right.svg"),
    ),
    (
        "icons/arrow-up.svg",
        include_bytes!("../assets/icons/arrow-up.svg"),
    ),
    (
        "icons/at-sign.svg",
        include_bytes!("../assets/icons/at-sign.svg"),
    ),
    (
        "icons/badge-check.svg",
        include_bytes!("../assets/icons/badge-check.svg"),
    ),
    (
        "icons/bell-off.svg",
        include_bytes!("../assets/icons/bell-off.svg"),
    ),
    ("icons/bell.svg", include_bytes!("../assets/icons/bell.svg")),
    ("icons/bike.svg", include_bytes!("../assets/icons/bike.svg")),
    (
        "icons/book-open.svg",
        include_bytes!("../assets/icons/book-open.svg"),
    ),
    (
        "icons/bookmark-fill.svg",
        include_bytes!("../assets/icons/bookmark-fill.svg"),
    ),
    (
        "icons/bookmark.svg",
        include_bytes!("../assets/icons/bookmark.svg"),
    ),
    ("icons/bot.svg", include_bytes!("../assets/icons/bot.svg")),
    ("icons/box.svg", include_bytes!("../assets/icons/box.svg")),
    (
        "icons/braces.svg",
        include_bytes!("../assets/icons/braces.svg"),
    ),
    (
        "icons/briefcase.svg",
        include_bytes!("../assets/icons/briefcase.svg"),
    ),
    ("icons/bug.svg", include_bytes!("../assets/icons/bug.svg")),
    (
        "icons/calendar-fill.svg",
        include_bytes!("../assets/icons/calendar-fill.svg"),
    ),
    (
        "icons/calendar-sf.svg",
        include_bytes!("../assets/icons/calendar-sf.svg"),
    ),
    (
        "icons/calendar.svg",
        include_bytes!("../assets/icons/calendar.svg"),
    ),
    (
        "icons/camera.svg",
        include_bytes!("../assets/icons/camera.svg"),
    ),
    ("icons/car.svg", include_bytes!("../assets/icons/car.svg")),
    (
        "icons/chart-bar.svg",
        include_bytes!("../assets/icons/chart-bar.svg"),
    ),
    (
        "icons/chart-line.svg",
        include_bytes!("../assets/icons/chart-line.svg"),
    ),
    (
        "icons/check-bold.svg",
        include_bytes!("../assets/icons/check-bold.svg"),
    ),
    (
        "icons/check.svg",
        include_bytes!("../assets/icons/check.svg"),
    ),
    (
        "icons/chevron-down-sf.svg",
        include_bytes!("../assets/icons/chevron-down-sf.svg"),
    ),
    (
        "icons/chevron-down.svg",
        include_bytes!("../assets/icons/chevron-down.svg"),
    ),
    (
        "icons/chevron-left.svg",
        include_bytes!("../assets/icons/chevron-left.svg"),
    ),
    (
        "icons/chevron-right-sf.svg",
        include_bytes!("../assets/icons/chevron-right-sf.svg"),
    ),
    (
        "icons/chevron-right.svg",
        include_bytes!("../assets/icons/chevron-right.svg"),
    ),
    (
        "icons/chevron-up.svg",
        include_bytes!("../assets/icons/chevron-up.svg"),
    ),
    (
        "icons/chevrons-up-down.svg",
        include_bytes!("../assets/icons/chevrons-up-down.svg"),
    ),
    (
        "icons/circle-alert.svg",
        include_bytes!("../assets/icons/circle-alert.svg"),
    ),
    (
        "icons/circle-arrow-up.svg",
        include_bytes!("../assets/icons/circle-arrow-up.svg"),
    ),
    (
        "icons/circle-badge-alert.svg",
        include_bytes!("../assets/icons/circle-badge-alert.svg"),
    ),
    (
        "icons/circle-check-fill.svg",
        include_bytes!("../assets/icons/circle-check-fill.svg"),
    ),
    (
        "icons/circle-check.svg",
        include_bytes!("../assets/icons/circle-check.svg"),
    ),
    (
        "icons/circle-dashed.svg",
        include_bytes!("../assets/icons/circle-dashed.svg"),
    ),
    (
        "icons/circle-dot.svg",
        include_bytes!("../assets/icons/circle-dot.svg"),
    ),
    (
        "icons/circle-half-fill.svg",
        include_bytes!("../assets/icons/circle-half-fill.svg"),
    ),
    (
        "icons/circle-stop.svg",
        include_bytes!("../assets/icons/circle-stop.svg"),
    ),
    (
        "icons/circle-x.svg",
        include_bytes!("../assets/icons/circle-x.svg"),
    ),
    (
        "icons/circle.svg",
        include_bytes!("../assets/icons/circle.svg"),
    ),
    (
        "icons/clock.svg",
        include_bytes!("../assets/icons/clock.svg"),
    ),
    (
        "icons/cloud.svg",
        include_bytes!("../assets/icons/cloud.svg"),
    ),
    ("icons/code.svg", include_bytes!("../assets/icons/code.svg")),
    (
        "icons/coffee.svg",
        include_bytes!("../assets/icons/coffee.svg"),
    ),
    (
        "icons/columns-2.svg",
        include_bytes!("../assets/icons/columns-2.svg"),
    ),
    (
        "icons/command.svg",
        include_bytes!("../assets/icons/command.svg"),
    ),
    (
        "icons/compass.svg",
        include_bytes!("../assets/icons/compass.svg"),
    ),
    ("icons/copy.svg", include_bytes!("../assets/icons/copy.svg")),
    ("icons/cpu.svg", include_bytes!("../assets/icons/cpu.svg")),
    (
        "icons/credit-card.svg",
        include_bytes!("../assets/icons/credit-card.svg"),
    ),
    (
        "icons/crosshair.svg",
        include_bytes!("../assets/icons/crosshair.svg"),
    ),
    ("icons/doc.svg", include_bytes!("../assets/icons/doc.svg")),
    (
        "icons/droplet.svg",
        include_bytes!("../assets/icons/droplet.svg"),
    ),
    (
        "icons/ellipsis-sf.svg",
        include_bytes!("../assets/icons/ellipsis-sf.svg"),
    ),
    (
        "icons/ellipsis.svg",
        include_bytes!("../assets/icons/ellipsis.svg"),
    ),
    (
        "icons/equal.svg",
        include_bytes!("../assets/icons/equal.svg"),
    ),
    (
        "icons/exclamation.svg",
        include_bytes!("../assets/icons/exclamation.svg"),
    ),
    (
        "icons/eye-off.svg",
        include_bytes!("../assets/icons/eye-off.svg"),
    ),
    ("icons/eye.svg", include_bytes!("../assets/icons/eye.svg")),
    (
        "icons/file-plus.svg",
        include_bytes!("../assets/icons/file-plus.svg"),
    ),
    (
        "icons/file-text.svg",
        include_bytes!("../assets/icons/file-text.svg"),
    ),
    ("icons/file.svg", include_bytes!("../assets/icons/file.svg")),
    (
        "icons/files.svg",
        include_bytes!("../assets/icons/files.svg"),
    ),
    (
        "icons/flag-fill.svg",
        include_bytes!("../assets/icons/flag-fill.svg"),
    ),
    ("icons/flag.svg", include_bytes!("../assets/icons/flag.svg")),
    (
        "icons/flame.svg",
        include_bytes!("../assets/icons/flame.svg"),
    ),
    (
        "icons/flask-conical.svg",
        include_bytes!("../assets/icons/flask-conical.svg"),
    ),
    (
        "icons/folder-fill.svg",
        include_bytes!("../assets/icons/folder-fill.svg"),
    ),
    (
        "icons/folder-question.svg",
        include_bytes!("../assets/icons/folder-question.svg"),
    ),
    (
        "icons/folder.svg",
        include_bytes!("../assets/icons/folder.svg"),
    ),
    (
        "icons/funnel.svg",
        include_bytes!("../assets/icons/funnel.svg"),
    ),
    (
        "icons/gamepad-2.svg",
        include_bytes!("../assets/icons/gamepad-2.svg"),
    ),
    ("icons/gift.svg", include_bytes!("../assets/icons/gift.svg")),
    (
        "icons/git-branch.svg",
        include_bytes!("../assets/icons/git-branch.svg"),
    ),
    (
        "icons/git-merge.svg",
        include_bytes!("../assets/icons/git-merge.svg"),
    ),
    (
        "icons/git-pull-request.svg",
        include_bytes!("../assets/icons/git-pull-request.svg"),
    ),
    (
        "icons/globe.svg",
        include_bytes!("../assets/icons/globe.svg"),
    ),
    (
        "icons/graduation-cap.svg",
        include_bytes!("../assets/icons/graduation-cap.svg"),
    ),
    (
        "icons/hammer.svg",
        include_bytes!("../assets/icons/hammer.svg"),
    ),
    ("icons/hand.svg", include_bytes!("../assets/icons/hand.svg")),
    (
        "icons/hard-drive.svg",
        include_bytes!("../assets/icons/hard-drive.svg"),
    ),
    (
        "icons/headphones.svg",
        include_bytes!("../assets/icons/headphones.svg"),
    ),
    (
        "icons/heart-pulse.svg",
        include_bytes!("../assets/icons/heart-pulse.svg"),
    ),
    (
        "icons/heart.svg",
        include_bytes!("../assets/icons/heart.svg"),
    ),
    (
        "icons/house.svg",
        include_bytes!("../assets/icons/house.svg"),
    ),
    (
        "icons/inbox.svg",
        include_bytes!("../assets/icons/inbox.svg"),
    ),
    ("icons/info.svg", include_bytes!("../assets/icons/info.svg")),
    ("icons/key.svg", include_bytes!("../assets/icons/key.svg")),
    (
        "icons/keyboard.svg",
        include_bytes!("../assets/icons/keyboard.svg"),
    ),
    (
        "icons/laptop.svg",
        include_bytes!("../assets/icons/laptop.svg"),
    ),
    (
        "icons/layers.svg",
        include_bytes!("../assets/icons/layers.svg"),
    ),
    (
        "icons/layout-grid.svg",
        include_bytes!("../assets/icons/layout-grid.svg"),
    ),
    ("icons/leaf.svg", include_bytes!("../assets/icons/leaf.svg")),
    (
        "icons/library-big.svg",
        include_bytes!("../assets/icons/library-big.svg"),
    ),
    (
        "icons/lightbulb.svg",
        include_bytes!("../assets/icons/lightbulb.svg"),
    ),
    ("icons/link.svg", include_bytes!("../assets/icons/link.svg")),
    (
        "icons/list-checks.svg",
        include_bytes!("../assets/icons/list-checks.svg"),
    ),
    (
        "icons/list-filter-sf.svg",
        include_bytes!("../assets/icons/list-filter-sf.svg"),
    ),
    ("icons/list.svg", include_bytes!("../assets/icons/list.svg")),
    (
        "icons/loader.svg",
        include_bytes!("../assets/icons/loader.svg"),
    ),
    (
        "icons/lock-alert.svg",
        include_bytes!("../assets/icons/lock-alert.svg"),
    ),
    ("icons/lock.svg", include_bytes!("../assets/icons/lock.svg")),
    ("icons/mail.svg", include_bytes!("../assets/icons/mail.svg")),
    ("icons/map.svg", include_bytes!("../assets/icons/map.svg")),
    (
        "icons/maximize.svg",
        include_bytes!("../assets/icons/maximize.svg"),
    ),
    (
        "icons/megaphone.svg",
        include_bytes!("../assets/icons/megaphone.svg"),
    ),
    (
        "icons/message-circle.svg",
        include_bytes!("../assets/icons/message-circle.svg"),
    ),
    (
        "icons/message-square-text.svg",
        include_bytes!("../assets/icons/message-square-text.svg"),
    ),
    (
        "icons/message-square.svg",
        include_bytes!("../assets/icons/message-square.svg"),
    ),
    (
        "icons/messages-square.svg",
        include_bytes!("../assets/icons/messages-square.svg"),
    ),
    ("icons/mic.svg", include_bytes!("../assets/icons/mic.svg")),
    (
        "icons/microscope.svg",
        include_bytes!("../assets/icons/microscope.svg"),
    ),
    (
        "icons/minus-bold.svg",
        include_bytes!("../assets/icons/minus-bold.svg"),
    ),
    (
        "icons/minus.svg",
        include_bytes!("../assets/icons/minus.svg"),
    ),
    (
        "icons/monitor.svg",
        include_bytes!("../assets/icons/monitor.svg"),
    ),
    (
        "icons/moon-fill.svg",
        include_bytes!("../assets/icons/moon-fill.svg"),
    ),
    ("icons/moon.svg", include_bytes!("../assets/icons/moon.svg")),
    (
        "icons/mouse-pointer-2.svg",
        include_bytes!("../assets/icons/mouse-pointer-2.svg"),
    ),
    (
        "icons/music.svg",
        include_bytes!("../assets/icons/music.svg"),
    ),
    (
        "icons/network.svg",
        include_bytes!("../assets/icons/network.svg"),
    ),
    (
        "icons/newspaper.svg",
        include_bytes!("../assets/icons/newspaper.svg"),
    ),
    (
        "icons/notebook-pen.svg",
        include_bytes!("../assets/icons/notebook-pen.svg"),
    ),
    (
        "icons/octagon-x-fill.svg",
        include_bytes!("../assets/icons/octagon-x-fill.svg"),
    ),
    (
        "icons/octagon-x.svg",
        include_bytes!("../assets/icons/octagon-x.svg"),
    ),
    (
        "icons/package.svg",
        include_bytes!("../assets/icons/package.svg"),
    ),
    (
        "icons/circle-minus.svg",
        include_bytes!("../assets/icons/circle-minus.svg"),
    ),
    (
        "icons/database.svg",
        include_bytes!("../assets/icons/database.svg"),
    ),
    (
        "icons/paintbrush.svg",
        include_bytes!("../assets/icons/paintbrush.svg"),
    ),
    (
        "icons/panel-bottom-fill.svg",
        include_bytes!("../assets/icons/panel-bottom-fill.svg"),
    ),
    (
        "icons/panel-left.svg",
        include_bytes!("../assets/icons/panel-left.svg"),
    ),
    (
        "icons/panel-right.svg",
        include_bytes!("../assets/icons/panel-right.svg"),
    ),
    (
        "icons/paperclip.svg",
        include_bytes!("../assets/icons/paperclip.svg"),
    ),
    (
        "icons/pencil.svg",
        include_bytes!("../assets/icons/pencil.svg"),
    ),
    (
        "icons/phone.svg",
        include_bytes!("../assets/icons/phone.svg"),
    ),
    (
        "icons/pin-off.svg",
        include_bytes!("../assets/icons/pin-off.svg"),
    ),
    ("icons/pin.svg", include_bytes!("../assets/icons/pin.svg")),
    (
        "icons/play-fill.svg",
        include_bytes!("../assets/icons/play-fill.svg"),
    ),
    (
        "icons/play-rectangle.svg",
        include_bytes!("../assets/icons/play-rectangle.svg"),
    ),
    ("icons/play.svg", include_bytes!("../assets/icons/play.svg")),
    ("icons/plug.svg", include_bytes!("../assets/icons/plug.svg")),
    ("icons/plus.svg", include_bytes!("../assets/icons/plus.svg")),
    (
        "icons/power.svg",
        include_bytes!("../assets/icons/power.svg"),
    ),
    (
        "icons/printer.svg",
        include_bytes!("../assets/icons/printer.svg"),
    ),
    (
        "icons/puzzle-fill.svg",
        include_bytes!("../assets/icons/puzzle-fill.svg"),
    ),
    (
        "icons/puzzle.svg",
        include_bytes!("../assets/icons/puzzle.svg"),
    ),
    (
        "icons/radio.svg",
        include_bytes!("../assets/icons/radio.svg"),
    ),
    (
        "icons/refresh-cw.svg",
        include_bytes!("../assets/icons/refresh-cw.svg"),
    ),
    (
        "icons/rocket.svg",
        include_bytes!("../assets/icons/rocket.svg"),
    ),
    (
        "icons/rotate-cw.svg",
        include_bytes!("../assets/icons/rotate-cw.svg"),
    ),
    (
        "icons/ruler.svg",
        include_bytes!("../assets/icons/ruler.svg"),
    ),
    (
        "icons/scissors.svg",
        include_bytes!("../assets/icons/scissors.svg"),
    ),
    (
        "icons/search.svg",
        include_bytes!("../assets/icons/search.svg"),
    ),
    (
        "icons/server.svg",
        include_bytes!("../assets/icons/server.svg"),
    ),
    (
        "icons/settings-fill.svg",
        include_bytes!("../assets/icons/settings-fill.svg"),
    ),
    (
        "icons/settings.svg",
        include_bytes!("../assets/icons/settings.svg"),
    ),
    (
        "icons/shield-check-fill.svg",
        include_bytes!("../assets/icons/shield-check-fill.svg"),
    ),
    (
        "icons/shield-check.svg",
        include_bytes!("../assets/icons/shield-check.svg"),
    ),
    (
        "icons/shield-x.svg",
        include_bytes!("../assets/icons/shield-x.svg"),
    ),
    (
        "icons/shield.svg",
        include_bytes!("../assets/icons/shield.svg"),
    ),
    (
        "icons/shopping-cart.svg",
        include_bytes!("../assets/icons/shopping-cart.svg"),
    ),
    (
        "icons/signpost.svg",
        include_bytes!("../assets/icons/signpost.svg"),
    ),
    (
        "icons/slash-circle.svg",
        include_bytes!("../assets/icons/slash-circle.svg"),
    ),
    (
        "icons/slash.svg",
        include_bytes!("../assets/icons/slash.svg"),
    ),
    (
        "icons/sliders-horizontal.svg",
        include_bytes!("../assets/icons/sliders-horizontal.svg"),
    ),
    (
        "icons/snowflake.svg",
        include_bytes!("../assets/icons/snowflake.svg"),
    ),
    (
        "icons/sparkles.svg",
        include_bytes!("../assets/icons/sparkles.svg"),
    ),
    (
        "icons/split.svg",
        include_bytes!("../assets/icons/split.svg"),
    ),
    (
        "icons/square-and-pencil.svg",
        include_bytes!("../assets/icons/square-and-pencil.svg"),
    ),
    (
        "icons/square-arrow-out-up-right.svg",
        include_bytes!("../assets/icons/square-arrow-out-up-right.svg"),
    ),
    (
        "icons/square-pen.svg",
        include_bytes!("../assets/icons/square-pen.svg"),
    ),
    (
        "icons/star-fill.svg",
        include_bytes!("../assets/icons/star-fill.svg"),
    ),
    ("icons/star.svg", include_bytes!("../assets/icons/star.svg")),
    (
        "icons/stop-fill.svg",
        include_bytes!("../assets/icons/stop-fill.svg"),
    ),
    (
        "icons/store.svg",
        include_bytes!("../assets/icons/store.svg"),
    ),
    ("icons/sun.svg", include_bytes!("../assets/icons/sun.svg")),
    (
        "icons/tag-fill.svg",
        include_bytes!("../assets/icons/tag-fill.svg"),
    ),
    ("icons/tag.svg", include_bytes!("../assets/icons/tag.svg")),
    (
        "icons/target.svg",
        include_bytes!("../assets/icons/target.svg"),
    ),
    (
        "icons/terminal.svg",
        include_bytes!("../assets/icons/terminal.svg"),
    ),
    (
        "icons/text-wrap.svg",
        include_bytes!("../assets/icons/text-wrap.svg"),
    ),
    (
        "icons/timer.svg",
        include_bytes!("../assets/icons/timer.svg"),
    ),
    (
        "icons/trash.svg",
        include_bytes!("../assets/icons/trash.svg"),
    ),
    (
        "icons/tree-pine.svg",
        include_bytes!("../assets/icons/tree-pine.svg"),
    ),
    (
        "icons/triangle-alert-fill.svg",
        include_bytes!("../assets/icons/triangle-alert-fill.svg"),
    ),
    (
        "icons/triangle-alert.svg",
        include_bytes!("../assets/icons/triangle-alert.svg"),
    ),
    (
        "icons/trophy.svg",
        include_bytes!("../assets/icons/trophy.svg"),
    ),
    (
        "icons/undo-2.svg",
        include_bytes!("../assets/icons/undo-2.svg"),
    ),
    (
        "icons/user-circle-badge-alert.svg",
        include_bytes!("../assets/icons/user-circle-badge-alert.svg"),
    ),
    ("icons/user.svg", include_bytes!("../assets/icons/user.svg")),
    (
        "icons/users.svg",
        include_bytes!("../assets/icons/users.svg"),
    ),
    (
        "icons/utensils.svg",
        include_bytes!("../assets/icons/utensils.svg"),
    ),
    (
        "icons/wand-sparkles.svg",
        include_bytes!("../assets/icons/wand-sparkles.svg"),
    ),
    (
        "icons/webhook.svg",
        include_bytes!("../assets/icons/webhook.svg"),
    ),
    (
        "icons/wifi-alert.svg",
        include_bytes!("../assets/icons/wifi-alert.svg"),
    ),
    ("icons/wifi.svg", include_bytes!("../assets/icons/wifi.svg")),
    (
        "icons/wrench.svg",
        include_bytes!("../assets/icons/wrench.svg"),
    ),
    (
        "icons/x-bold.svg",
        include_bytes!("../assets/icons/x-bold.svg"),
    ),
    ("icons/x.svg", include_bytes!("../assets/icons/x.svg")),
    (
        "icons/zap-fill.svg",
        include_bytes!("../assets/icons/zap-fill.svg"),
    ),
    ("icons/zap.svg", include_bytes!("../assets/icons/zap.svg")),
];

/// The asset source to give `Application::with_assets`.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(ICON_FILES
            .iter()
            .find(|(p, _)| *p == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(ICON_FILES
            .iter()
            .filter(|(p, _)| p.starts_with(path))
            .map(|(p, _)| SharedString::from(*p))
            .collect())
    }
}

/// Gives the bundled fonts to GPUI's text system. Call once at start.
pub fn register_fonts(cx: &App) -> Result<()> {
    register_fonts_into(cx.text_system())
}

/// The same for a text system held without an app.
pub fn register_fonts_into(system: &gpui::TextSystem) -> Result<()> {
    system.add_fonts(FONT_FILES.iter().map(|b| Cow::Borrowed(*b)).collect())
}

/// Chooses the family every text style draws in: `wanted` (the desktop's UI font, from `desk_platform::font`) when the system font
/// or an installed family of that name, else the bundled Inter. Call once at start, after [`register_fonts`] and before the first
/// window. Gives the family chosen.
pub fn use_text_family(system: &gpui::TextSystem, wanted: Option<&str>) -> String {
    let names = system.all_font_names();
    let chosen = castle_tokens::resolve_text_family(wanted, |f| names.iter().any(|n| n == f));
    castle_tokens::set_text_family(&chosen);
    chosen
}

/// Names of the embedded icons (without folder and extension), for tests and galleries.
pub fn icon_names() -> impl Iterator<Item = &'static str> {
    ICON_FILES
        .iter()
        .map(|(p, _)| p.trim_start_matches("icons/").trim_end_matches(".svg"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_load_by_path() {
        let a = Assets;
        let svg = a.load("icons/search.svg").unwrap().unwrap();
        assert!(std::str::from_utf8(&svg).unwrap().contains("<svg"));
        assert!(a.load("icons/nope.svg").unwrap().is_none());
        assert!(icon_names().any(|n| n == "chevron-down"));
    }

    #[test]
    fn every_icon_file_is_embedded() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/icons");
        let on_disk: std::collections::BTreeSet<String> = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter(|n| n.ends_with(".svg"))
            .map(|n| n.trim_end_matches(".svg").to_string())
            .collect();
        let embedded: std::collections::BTreeSet<String> = icon_names().map(String::from).collect();
        assert_eq!(on_disk, embedded);
    }

    #[test]
    fn fonts_are_real_font_files() {
        for f in FONT_FILES {
            assert!(
                f.starts_with(&[0, 1, 0, 0]) || f.starts_with(b"OTTO") || f.starts_with(b"true"),
                "not a ttf"
            );
        }
    }
}
