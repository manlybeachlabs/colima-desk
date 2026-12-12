// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The coloured tile of a container (a colour and a glyph from its image) and the stack of a Compose project (a colour from its name).

use castle_kit::symbols::Weight;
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

/// The SF Symbol of an image (`ContainersListModel.imageSymbol`): the Mac draws this one where [`glyph_of`] is the Lucide drawing.
pub fn symbol_of_image(image: &str) -> &'static str {
    match image_name(image) {
        "postgres" | "mysql" | "mariadb" | "mongo" => "cylinder.split.1x2",
        "redis" | "memcached" => "bolt.horizontal",
        "nginx" | "httpd" | "caddy" | "traefik" => "globe",
        "node" | "python" | "ruby" | "golang" => "chevron.left.forwardslash.chevron.right",
        "prometheus" | "grafana" => "chart.xyaxis.line",
        "ubuntu" | "alpine" | "debian" | "busybox" => "terminal",
        _ => "shippingbox",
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
        // OutlineRow's tile: the symbol at 14, semibold, white.
        .child(
            icon(glyph_of(&c.image), 16.0, gpui::white())
                .symbol(symbol_of_image(&c.image))
                .point(14.0)
                .weight(Weight::Semibold),
        )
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
        // OutlineRow's project mark: `square.stack.3d.up.fill`, 19 regular, hierarchical.
        .child(
            icon("layers:square.stack.3d.up.fill", 24.0, project_hue(name))
                .point(19.0)
                .weight(Weight::Regular)
                .hierarchical(),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::Rgba;

    fn hex(h: Hsla) -> u32 {
        let c: Rgba = h.into();
        ((c.r * 255.0).round() as u32) << 16
            | ((c.g * 255.0).round() as u32) << 8
            | (c.b * 255.0).round() as u32
    }

    #[test]
    fn case_ctrlist_96_image_glyphs_are_the_swift_ones() {
        for (image, glyph) in [
            ("postgres:16", "database"),
            ("mysql:8.4", "database"),
            ("redis:7", "zap"),
            ("nginx:1.27", "globe"),
            ("node:22-alpine", "code"),
            ("python:3.12-slim", "code"),
            ("prom/prometheus:v3.0.0", "chart-line"),
            ("grafana/grafana:11.3.0", "chart-line"),
            ("alpine:3.20", "terminal"),
            ("ghcr.io/acme/api:1.2", "package"),
            ("wordpress:6", "package"),
        ] {
            assert_eq!(glyph_of(image), glyph, "{image}");
        }
    }

    #[test]
    fn case_ctrlist_96_tile_colours_follow_the_image_name_as_the_swift_app() {
        // FNV-1a of the name without registry and tag, over the ten hues of `OutlineHue` (blue, purple, pink, orange, teal, green,
        // indigo, red, yellow, mint): the Swift app's picture has mysql orange, redis blue, backup (alpine) yellow, api (node) red.
        assert_eq!(hex(hue_of("mysql:8.4")), 0xF58F2E);
        assert_eq!(hex(hue_of("alpine:3.20")), 0xE0AD1A);
        assert_eq!(hex(hue_of("node:22-alpine")), 0xE64D45);
        assert_eq!(
            hex(hue_of("nginx:1.27")),
            hex(hue_of("registry.example.com/web/nginx:9"))
        );
        // A project's stack uses the seven far-apart hues.
        let blog = hex(project_hue("blog"));
        assert!(
            [0x337DF5, 0x9E5CDB, 0xED548F, 0xF58F2E, 0x45B35C, 0xE0AD1A, 0x26A8BD].contains(&blog)
        );
    }

    #[test]
    fn case_ctrlist_96_the_dot_is_orange_when_unhealthy_or_paused_blue_when_restarting() {
        let clients = desk_fakes::World::load("busy-20").unwrap().clients();
        let mut c = futures_lite::future::block_on(
            clients
                .containers
                .list(&desk_model::TargetId::colima("default")),
        )
        .unwrap()
        .remove(0);
        c.health = ContainerHealth::None;
        c.state = ContainerState::Running;
        assert_eq!(tone_of(&c), Tone::Green);
        c.health = ContainerHealth::Unhealthy;
        assert_eq!(tone_of(&c), Tone::Orange);
        c.health = ContainerHealth::None;
        c.state = ContainerState::Paused;
        assert_eq!(tone_of(&c), Tone::Orange);
        c.state = ContainerState::Restarting;
        assert_eq!(tone_of(&c), Tone::Accent);
        c.state = ContainerState::Dead;
        assert_eq!(tone_of(&c), Tone::Red);
        c.state = ContainerState::Exited;
        assert_eq!(tone_of(&c), Tone::Gray);
    }
}
