// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The desktop's UI font: the one place that names the text family per system.
//!
//! * Linux: GNOME's `font-name` (what Settings > Appearance > Interface Text shows: "Ubuntu Sans 11"), else fontconfig's `system-ui`
//!   (KDE, XFCE and the rest answer there), else nothing.
//! * Mac: the system font (SF Pro), as the Swift app.
//! * Anywhere else, nothing.
//!
//! "Nothing" makes the app use Inter, which it carries. The app calls [`desktop_ui_font`] once at start and hands the family to
//! `castle_tokens::set_text_family` (after checking the family is installed). The system is read at run time, so only this crate
//! decides by system.

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// What the desktop calls its UI font: the family, and the size it sets it at when it says one.
#[derive(Clone, Debug, PartialEq)]
pub struct DesktopFont {
    pub family: String,
    /// The desktop's size in points (GNOME's 11 in "Ubuntu Sans 11"); `None` when the system gives no size.
    pub size_points: Option<f32>,
    /// The person's own text scaling on top (GNOME's `text-scaling-factor`: Settings > Accessibility > Large Text); 1 when none.
    pub scaling: f32,
}

impl DesktopFont {
    /// The size of the desktop's UI text in pixels at 96 dpi (11 pt is 14.67 px), with the text scaling; `None` when the system
    /// names no size (fontconfig, the Mac).
    pub fn body_px(&self) -> Option<f32> {
        self.size_points.map(|p| p * 96.0 / 72.0 * self.scaling)
    }
}

/// GPUI's name for the system font on the Mac (SF Pro).
const MAC_SYSTEM_FONT: &str = ".SystemUIFont";

/// Words a font description puts between the family and the size ("Cantarell Bold 11"): they are the style, not the family.
const STYLE_WORDS: &[&str] = &[
    "Thin",
    "ExtraLight",
    "Extra-Light",
    "UltraLight",
    "Ultra-Light",
    "Light",
    "Regular",
    "Normal",
    "Book",
    "Medium",
    "SemiBold",
    "Semi-Bold",
    "DemiBold",
    "Demi-Bold",
    "Bold",
    "ExtraBold",
    "Extra-Bold",
    "UltraBold",
    "Ultra-Bold",
    "Heavy",
    "Black",
    "Italic",
    "Oblique",
    "Condensed",
    "Semi-Condensed",
    "Expanded",
];

/// A Pango font description as GNOME stores it (`'Ubuntu Sans 11'`, with or without the quotes `gsettings` prints): the family and size.
pub fn parse_font_description(text: &str) -> Option<DesktopFont> {
    let text = text.trim().trim_matches('\'').trim_matches('"').trim();
    // A "Family,Alternative Size" list names the first.
    let mut words: Vec<&str> = text.split_whitespace().collect();
    let size_points = match words.last().and_then(|w| w.parse::<f32>().ok()) {
        Some(n) if n > 0.0 => {
            words.pop();
            Some(n)
        }
        _ => None,
    };
    while words.len() > 1 && words.last().is_some_and(|w| STYLE_WORDS.contains(w)) {
        words.pop();
    }
    let family = words.join(" ");
    let family = family.split(',').next().unwrap_or("").trim().to_string();
    (!family.is_empty()).then_some(DesktopFont {
        family,
        size_points,
        scaling: 1.0,
    })
}

/// The answer for system `os` (`std::env::consts::OS`) given what GNOME and fontconfig said (`None` when they could not be asked).
/// Pure, so a test can try every system.
pub fn font_for(os: &str, gnome: Option<&str>, fontconfig: Option<&str>) -> Option<DesktopFont> {
    match os {
        "macos" => Some(DesktopFont {
            family: MAC_SYSTEM_FONT.to_string(),
            size_points: None,
            scaling: 1.0,
        }),
        "linux" => gnome
            .and_then(parse_font_description)
            .or_else(|| fontconfig.and_then(parse_font_description)),
        _ => None,
    }
}

/// The UI font of this desktop, asked now (a few milliseconds at most: a few short programs, each given a second).
pub fn desktop_ui_font() -> Option<DesktopFont> {
    let os = std::env::consts::OS;
    if os != "linux" {
        return font_for(os, None, None);
    }
    let gnome = run_for_line(
        "gsettings",
        &["get", "org.gnome.desktop.interface", "font-name"],
    );
    // Only when GNOME said nothing: fontconfig's `system-ui` is the generic answer (its first family, no style).
    let fontconfig = if gnome.is_none() {
        run_for_line("fc-match", &["-f", "%{family[0]}", "system-ui"])
    } else {
        None
    };
    let mut font = font_for(os, gnome.as_deref(), fontconfig.as_deref())?;
    if gnome.is_some() {
        let factor = run_for_line(
            "gsettings",
            &["get", "org.gnome.desktop.interface", "text-scaling-factor"],
        );
        font.scaling = factor.as_deref().map_or(1.0, parse_scaling);
    }
    Some(font)
}

/// GNOME's `text-scaling-factor` as `gsettings` prints it (`1.0`, `1.25`); 1 for anything else or a value outside 0.5 to 3.
pub fn parse_scaling(text: &str) -> f32 {
    text.trim()
        .trim_start_matches("double ")
        .parse::<f32>()
        .ok()
        .filter(|f| (0.5..=3.0).contains(f))
        .unwrap_or(1.0)
}

/// The first line a program prints, `None` when it is missing, fails, prints nothing or takes over a second.
fn run_for_line(program: &str, args: &[&str]) -> Option<String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let started = Instant::now();
    loop {
        match child.try_wait().ok()? {
            Some(status) if status.success() => break,
            Some(_) => return None,
            None if started.elapsed() > Duration::from_secs(1) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    }
    let mut out = String::new();
    std::io::Read::read_to_string(&mut child.stdout.take()?, &mut out).ok()?;
    let line = out.lines().next()?.trim().to_string();
    (!line.is_empty()).then_some(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gnome_font_name_gives_the_family_and_the_size() {
        assert_eq!(
            parse_font_description("'Ubuntu Sans 11'"),
            Some(DesktopFont {
                family: "Ubuntu Sans".into(),
                size_points: Some(11.0),
                scaling: 1.0
            })
        );
        assert_eq!(
            parse_font_description("Cantarell Bold 10.5"),
            Some(DesktopFont {
                family: "Cantarell".into(),
                size_points: Some(10.5),
                scaling: 1.0
            }),
            "a style word is not part of the family"
        );
        assert_eq!(
            parse_font_description("Noto Sans").map(|f| f.family),
            Some("Noto Sans".to_string()),
            "fontconfig prints no size"
        );
    }

    #[test]
    fn the_body_size_is_points_at_96_dpi_times_the_text_scaling() {
        let ubuntu = parse_font_description("'Ubuntu Sans 11'").unwrap();
        assert!((ubuntu.body_px().unwrap() - 14.6667).abs() < 1e-3);
        let large = DesktopFont {
            scaling: 1.25,
            ..ubuntu
        };
        assert!((large.body_px().unwrap() - 18.3333).abs() < 1e-3);
        assert_eq!(parse_font_description("Noto Sans").unwrap().body_px(), None);
        assert_eq!(parse_scaling("1.25"), 1.25);
        assert_eq!(parse_scaling("uint32 7"), 1.0);
        assert_eq!(parse_scaling("0.0"), 1.0);
    }

    #[test]
    fn nothing_or_blank_is_nothing() {
        assert_eq!(parse_font_description(""), None);
        assert_eq!(parse_font_description("''"), None);
        assert_eq!(parse_font_description("11"), None);
    }

    #[test]
    fn linux_follows_gnome_then_fontconfig_then_nothing() {
        let both = font_for("linux", Some("'Ubuntu Sans 11'"), Some("Noto Sans")).unwrap();
        assert_eq!(both.family, "Ubuntu Sans");
        let fc_only = font_for("linux", None, Some("Noto Sans")).unwrap();
        assert_eq!(fc_only.family, "Noto Sans");
        assert_eq!(
            font_for("linux", None, None),
            None,
            "the app then uses Inter"
        );
    }

    #[test]
    fn the_mac_uses_the_system_font_whatever_else_is_said() {
        let mac = font_for("macos", Some("'Ubuntu Sans 11'"), Some("Noto Sans")).unwrap();
        assert_eq!(mac.family, ".SystemUIFont");
        assert_eq!(mac.size_points, None);
    }

    #[test]
    fn other_systems_name_nothing() {
        assert_eq!(font_for("windows", None, None), None);
    }
}
