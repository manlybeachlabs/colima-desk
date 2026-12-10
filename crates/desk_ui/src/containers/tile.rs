// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The coloured tile of a container (a colour and a glyph from its image) and the stack of a Compose project (a colour from its name).

use castle_kit::{icon, status_dot, Theme, Tone};
use castle_tokens::metrics;
use desk_model::{Container, ContainerHealth, ContainerState};
use gpui::{div, prelude::*, px, rgb, Div, Hsla};

/// The ten tile colours of the Swift app's `OutlineHue`, in its order (blue, purple, pink, orange, teal, green, indigo, red, yellow, mint).
const HUES: [u32; 10] = [
    0x337DF5, 0x9E5CDB, 0xED548F, 0xF58F2E, 0x26A8BD, 0x45B35C, 0x5E61DB, 0xE64D45, 0xE0AD1A,
    0x33BD9E,
];
/// The seven colours of Compose project stacks, far apart (`OutlineHue.projectHues`: blue, purple, pink, orange, green, yellow, teal).
const PROJECT_HUES: [usize; 7] = [0, 1, 2, 3, 5, 8, 4];

/// FNV-1a over the bytes, as `OutlineHue` (the same colour for the same name in both apps).
fn fnv(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    })
}

/// The name of an image without its registry and tag: `ghcr.io/acme/api:1.2` is `api`.
pub fn image_name(image: &str) -> &str {
    let name = image.rsplit('/').next().unwrap_or(image);
    name.split(':').next().unwrap_or(name)
}

/// The tile colour of an image (`ContainersListModel.imageHue`).
pub fn hue_of(image: &str) -> Hsla {
    rgb(HUES[(fnv(image_name(image)) % HUES.len() as u64) as usize]).into()
}

/// The colour of a Compose project's stack (`OutlineHue.project`).
pub fn project_hue(name: &str) -> Hsla {
    rgb(HUES[PROJECT_HUES[(fnv(name) % PROJECT_HUES.len() as u64) as usize]]).into()
}

/// The glyph of an image (`ContainersListModel.imageSymbol`): a database, a bolt for a cache, a globe for a web server, code for a
/// language, a chart for metrics, a terminal for a base image, a box for the rest.
pub fn glyph_of(image: &str) -> &'static str {
    match image_name(image) {
        "postgres" | "mysql" | "mariadb" | "mongo" => "database",
        "redis" | "memcached" => "zap",
        "nginx" | "httpd" | "caddy" | "traefik" => "globe",
        "node" | "python" | "ruby" | "golang" => "code",
        "prometheus" | "grafana" => "chart-line",
        "ubuntu" | "alpine" | "debian" | "busybox" => "terminal",
        _ => "package",
    }
}

/// The tone of the state dot (`ContainersListModel.tone`): green running, orange when unhealthy or paused, blue restarting, red dead.
pub fn tone_of(c: &Container) -> Tone {
    match c.state {
        ContainerState::Running if c.health == ContainerHealth::Unhealthy => Tone::Orange,
        ContainerState::Running => Tone::Green,
        ContainerState::Restarting => Tone::Accent,
        ContainerState::Paused => Tone::Orange,
        ContainerState::Dead => Tone::Red,
        _ => Tone::Gray,
    }
}

/// A 28 pt tile with the state dot on its corner.
pub fn container_tile(c: &Container, theme: &Theme) -> Div {
    let hue = hue_of(&c.image);
    div()
        .relative()
        .size(px(28.0))
        .flex_none()
        .rounded(px(metrics::tile_radius(28.0)))
        .bg(hue)
        .flex()
        .items_center()
        .justify_center()
        .child(icon(glyph_of(&c.image), 16.0, gpui::white()))
        .child(
            status_dot(tone_of(c), 10.0, theme)
                .absolute()
                .right(px(-3.0))
                .bottom(px(-3.0))
                .border(px(1.5))
                .border_color(theme.color(&castle_tokens::color::PAGE)),
        )
}

/// A project's stack, in the colour of its name.
pub fn project_stack(name: &str) -> Div {
    div()
        .size(px(28.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .child(icon("layers", 24.0, project_hue(name)))
}
