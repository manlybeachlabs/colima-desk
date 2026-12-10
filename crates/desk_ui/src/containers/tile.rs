// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The coloured tile of a container (a colour and a glyph from its image) and the stack of a Compose project (a colour from its name).

use castle_kit::{icon, status_dot, Theme, Tone};
use castle_tokens::metrics;
use desk_model::{Container, ContainerHealth, ContainerState};
use gpui::{div, prelude::*, px, rgb, Div, Hsla};

/// Seven far-apart hues (containers-list-S42): blog, metrics and shop differ.
const HUES: [u32; 7] = [
    0x4CB26E, 0x3B82F6, 0xE0A820, 0xA855F7, 0xEF5350, 0xF59A3F, 0x14B8A6,
];

fn hash(text: &str) -> usize {
    text.bytes().fold(5381usize, |h, b| {
        h.wrapping_mul(33).wrapping_add(b as usize)
    })
}

pub fn hue_of(text: &str) -> Hsla {
    rgb(HUES[hash(text) % HUES.len()]).into()
}

/// The glyph of an image: a database, a web server, a language, a queue.
pub fn glyph_of(image: &str) -> &'static str {
    let name = image.rsplit('/').next().unwrap_or(image);
    let name = name.split(':').next().unwrap_or(name);
    match name {
        "postgres" | "mysql" | "mariadb" | "mongo" | "redis" | "memcached" => "hard-drive",
        "nginx" | "httpd" | "caddy" | "traefik" | "wordpress" => "globe",
        "prometheus" | "grafana" => "chart-line",
        "alpine" | "ubuntu" | "debian" | "busybox" => "terminal",
        "node" | "python" | "golang" | "ruby" | "php" | "openjdk" => "code",
        _ => "box",
    }
}

/// The tone of the state dot: green running, grey stopped, orange paused or unhealthy.
pub fn tone_of(c: &Container) -> Tone {
    match (c.state, c.health) {
        (_, ContainerHealth::Unhealthy) => Tone::Orange,
        (ContainerState::Paused, _) => Tone::Orange,
        (ContainerState::Running, _) => Tone::Green,
        (ContainerState::Restarting, _) => Tone::Orange,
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
        .child(icon("layers", 24.0, hue_of(name)))
}
