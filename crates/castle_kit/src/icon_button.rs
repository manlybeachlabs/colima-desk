// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! A quiet icon button: a 24 pt (small) or 28 pt square with the 6 pt control radius with a soft fill on hover that fades out on `snappy`,
//! the selected fill while pressed, and the pressed fill when hovered while on.
//! Mac twin: `.buttonStyle(.kit(.icon, size: .small))` in `Kit/Components/Buttons`.

use crate::{hover_fade, icon, Theme, Tip, TipExt as _};
use castle_tokens::{color, icon as icon_size, size, Radius};
use gpui::{div, prelude::*, px, App, ElementId, Stateful, Window};

/// `small` is the 24 pt button (rows, headers, the foot) with a 12 pt glyph; otherwise the 28 pt one with a 14 pt glyph. `on` draws the
/// soft selected fill. Radius 6 (`.control`); the ink turns from secondary to full on hover or while on (`KitButtonBody.ink`).
#[allow(clippy::too_many_arguments)] // the look, and the window and app a keyed hover state needs
pub fn icon_button(
    id: impl Into<ElementId>,
    name: &'static str,
    tip: impl Into<Tip>,
    small: bool,
    on: bool,
    speed: f32,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<gpui::Div> {
    icon_button_glyph(
        id,
        name,
        tip.into(),
        small,
        on,
        None,
        None,
        None,
        speed,
        theme,
        window,
        cx,
    )
}

/// The foot's two-tone list glyph button: `fill` is the pale layer under the `name` strokes; `on` lights the page's button
/// (`kitOn`: the selected fill and full ink).
#[allow(clippy::too_many_arguments)]
pub fn foot_glyph_button(
    id: impl Into<ElementId>,
    name: &'static str,
    tip: impl Into<Tip>,
    fill: &'static str,
    on: bool,
    speed: f32,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<gpui::Div> {
    let tint = if on { color::TEXT } else { color::TEXT2 };
    icon_button_glyph(
        id,
        name,
        tip.into(),
        true,
        on,
        Some((icon_size::LIST_GLYPH, tint)),
        Some(fill),
        None,
        speed,
        theme,
        window,
        cx,
    )
}

/// The small icon button with a glyph of its own size: SF symbols at 12 pt medium look about 14 pt tall, a Lucide drawing at 12 looks
/// 11 (the answer actions, `TRANSCRIPT.md` B6). Ink and hover as `icon_button`.
#[allow(clippy::too_many_arguments)]
pub fn icon_button_sized(
    id: impl Into<ElementId>,
    name: &'static str,
    tip: impl Into<Tip>,
    glyph: f32,
    speed: f32,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<gpui::Div> {
    icon_button_glyph(
        id,
        name,
        tip.into(),
        true,
        false,
        None,
        None,
        Some(glyph),
        speed,
        theme,
        window,
        cx,
    )
}

/// An icon button whose glyph is the list glyph the Mac draws with `.kitListGlyph()`: the given size in the quiet `ICON_TINT`, and
/// it does not change ink on hover (the sidebar foot, `SidebarParts.swift:452`).
#[allow(clippy::too_many_arguments)]
pub fn list_glyph_button(
    id: impl Into<ElementId>,
    name: &'static str,
    tip: impl Into<Tip>,
    speed: f32,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<gpui::Div> {
    icon_button_glyph(
        id,
        name,
        tip.into(),
        true,
        false,
        Some((icon_size::LIST_GLYPH, color::TEXT2)),
        None,
        None,
        speed,
        theme,
        window,
        cx,
    )
}

/// `from` to `to` by `t` (0 to 1), channel by channel.
fn mix(from: gpui::Hsla, to: gpui::Hsla, t: f32) -> gpui::Hsla {
    let f = |a: f32, b: f32| a + (b - a) * t;
    gpui::Hsla {
        h: f(from.h, to.h),
        s: f(from.s, to.s),
        l: f(from.l, to.l),
        a: f(from.a, to.a),
    }
}

#[allow(clippy::too_many_arguments)]
fn icon_button_glyph(
    id: impl Into<ElementId>,
    name: &'static str,
    tip: Tip,
    small: bool,
    on: bool,
    fixed: Option<(f32, color::ColorToken)>,
    fill: Option<&'static str>,
    glyph_size: Option<f32>,
    speed: f32,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<gpui::Div> {
    let id: ElementId = id.into();
    crate::tooltip::note_icon_only(window, &id.to_string(), Some(&tip));
    let side = if small {
        size::CONTROL_SMALL
    } else {
        size::CONTROL_REGULAR
    };
    let scale = window.scale_factor();
    let glyph = glyph_size.unwrap_or(if small {
        icon_size::SMALL
    } else {
        icon_size::REGULAR
    });
    let base = div()
        .id(id.clone())
        .relative()
        .size(px(side))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(Radius::Control.points().unwrap_or(6.0)))
        .cursor_pointer();
    // Mac `Buttons.swift:208-211`: pressed lays the selected fill; on lays it too, and a hover over an "on" button steps to the
    // pressed fill. Hover in is at once, out eases on `snappy` (M31).
    let (base, hovered) = if on {
        // The base fill eases from the selected fill to the pressed fill with the hover level, so a hover shows the pressed fill
        // alone, not one laid over the other (Q8).
        let (el, hover) = hover_fade(
            base,
            ElementId::from((id, "fade")),
            gpui::transparent_black(),
            speed,
            false,
            window,
            cx,
        );
        let selected = theme.color(&color::LIST_SELECTED);
        let pressed = theme.color(&color::FILL2);
        (
            el.bg(mix(selected, pressed, hover.level))
                .active(|s| s.bg(selected)),
            hover.hovered,
        )
    } else {
        let (el, hover) = hover_fade(
            base,
            ElementId::from((id, "fade")),
            theme.color(&color::HOVER),
            speed,
            false,
            window,
            cx,
        );
        (
            el.active(|s| s.bg(theme.color(&color::LIST_SELECTED))),
            hover.hovered,
        )
    };
    let (glyph, ink) = match fixed {
        Some((size, tint)) => (size, tint),
        None if hovered || on => (glyph, color::TEXT),
        None => (glyph, color::TEXT2),
    };
    // A two-tone glyph (the foot's calendar, puzzle and gear): the pale fill layer under the stroke layer, as `kitListGlyph()`.
    let base = match fill {
        Some(layer) => base.child(div().absolute().inset_0().child(
            crate::round_action::centred_in(side, glyph, scale, |g| {
                icon(layer, g, theme.color(&color::TEXT2))
                    .point(12.0)
                    .weight(crate::symbols::Weight::Medium)
                    .into_any_element()
            }),
        )),
        None => base,
    };
    // S-M7 / SB-M2: the glyph on whole device pixels with the button's parity, so the gaps are equal at 125 to 175 %.
    base.child(
        div()
            .absolute()
            .inset_0()
            .child(crate::round_action::centred_in(side, glyph, scale, |g| {
                // A row action: 12 pt medium (`OutlineRow.swift:310`).
                icon(name, g, theme.color(&ink))
                    .point(12.0)
                    .weight(crate::symbols::Weight::Medium)
                    .into_any_element()
            })),
    )
    .child(crate::tooltip::anchor())
    .tip(tip)
}
