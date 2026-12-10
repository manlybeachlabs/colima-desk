//! The token table as Markdown, for reports and for the golden test.

use crate::{color, metrics, motion::Spring, shadow::SurfaceLevel, typography::TextStyle};

/// Colour table: Swift name, Rust name, light, dark, light (contrast), dark (contrast).
pub fn colors_markdown() -> String {
    let mut out = String::from("| Swift name | Rust name | light | dark | light (contrast) | dark (contrast) |\n|---|---|---|---|---|---|\n");
    for t in color::ALL {
        out.push_str(&format!(
            "| `{}` | `color::{}` | {} | {} | {} | {} |\n",
            t.swift,
            t.rust,
            t.light.describe(),
            t.dark.describe(),
            t.light_contrast.describe(),
            t.dark_contrast.describe()
        ));
    }
    out
}

/// Type, radii, spacing, shadows and motion.
pub fn scale_markdown() -> String {
    let mut out =
        String::from("| Swift text style | size | weight | family |\n|---|---|---|---|\n");
    for s in TextStyle::ALL {
        out.push_str(&format!(
            "| `{}` | {} | {} | {} |\n",
            s.swift_name(),
            s.size(),
            s.weight(),
            s.family().name()
        ));
    }
    out.push_str("\n| Swift radius | points |\n|---|---|\n");
    for r in metrics::Radius::ALL {
        out.push_str(&format!(
            "| `{}` | {} |\n",
            r.swift_name(),
            r.points().unwrap_or(0.0)
        ));
    }
    out.push_str("\n| Swift space | points |\n|---|---|\n");
    for s in metrics::Space::ALL {
        out.push_str(&format!("| `{}` | {} |\n", s.swift_name(), s.points()));
    }
    out.push_str("\n| surface | layers (opacity, blur, y) light | dark |\n|---|---|---|\n");
    for s in SurfaceLevel::ALL {
        let f = |dark: bool| {
            let v = s.shadow(dark);
            if v.is_empty() {
                "none".to_string()
            } else {
                v.iter()
                    .map(|l| format!("{:.2}/{}/{}", l.opacity, l.radius, l.y))
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        };
        out.push_str(&format!("| {} | {} | {} |\n", s.name(), f(false), f(true)));
    }
    out.push_str("\n| Swift animation | duration (s) |\n|---|---|\n");
    for s in Spring::ALL {
        out.push_str(&format!(
            "| {:?} (`{}`) | {} |\n",
            s,
            s.swift_name(),
            s.duration()
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn table_has_a_row_per_token() {
        let t = super::colors_markdown();
        assert_eq!(t.lines().count(), 2 + crate::color::ALL.len());
        assert!(t.contains("| `page` | `color::PAGE` | #F3F3F6 | #161618 |"));
    }

    /// `cargo test -p castle_tokens -- --nocapture print_token_table` prints it.
    #[test]
    fn print_token_table() {
        println!("{}\n{}", super::colors_markdown(), super::scale_markdown());
    }
}
