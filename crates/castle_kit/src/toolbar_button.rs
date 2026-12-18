// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! Craft's toolbar button: a raised capsule (a 36 pt circle for an icon, a capsule that hugs icon and text for the branch pill)
//! with a slight top-to-bottom gradient fill, a 0.5 pt ring and, in light, a soft shadow; hover, selected and pressed lay a quiet
//! fill over it. Mac twin: `.buttonStyle(.kit(.toolbar))` and `.kit(.toolbarLabel))` in `Kit/Components/Buttons.swift:24-29,
//! 143-182`.

use crate::{hover_fade, icon, text_style, Theme, Tip, TipExt as _};
use castle_tokens::{color, size, TextStyle};
use gpui::{
    black, div, linear_color_stop, linear_gradient, point, prelude::*, px, App, BoxShadow,
    ElementId, Hsla, SharedString, Stateful, Window,
};

/// The glyph of the icon-only toolbar button (`KitIconSize.large`).
pub const GLYPH: f32 = 16.0;
/// Horizontal padding of the labelled capsule (`KitControlSize.regular.horizontal`).
pub const LABEL_PADDING: f32 = 12.0;

/// Light only: the soft shadow under the raised fill (`black.opacity(0.08), radius 1.5, y 0.5`); dark has none.
fn raised_shadow(dark: bool) -> Vec<BoxShadow> {
    if dark {
        return Vec::new();
    }
    vec![BoxShadow {
        color: Hsla { a: 0.08, ..black() },
        offset: point(px(0.0), px(0.5)),
        blur_radius: px(1.5),
        spread_radius: px(0.0),
        inset: false,
    }]
}

/// Sonoma and Sequoia in dark (no glass): a quiet disc. The heavy grey fill and bright rim of the opaque glass look wrong next to the flat
/// sidebar, so the fill is the translucent `fill` and the rim the `sep` hairline, as the system's own bordered controls (light and 26+ keep
/// their look).
fn quiet_dark(theme: &Theme) -> bool {
    theme.is_dark() && crate::system_look::before_tahoe()
}

/// The fill of the flat disc: the opaque glass grey, or in [`quiet_dark`] the translucent `fill`.
pub fn flat_fill(theme: &Theme) -> Hsla {
    if quiet_dark(theme) {
        theme.color(&color::FILL)
    } else {
        theme.color(&color::GLASS_OPAQUE)
    }
}

/// The ring of the flat disc (what draws where there is no glass). Tahoe's flat disc keeps the glass rim, a white hairline. Before macOS 26
/// (Sonoma, Sequoia: no glass at all) the disc is the bordered control of those systems: in light a hairline of ink (black at 18 %) that
/// shows against the grey fill and the page, in dark the quiet `sep` hairline ([`quiet_dark`]).
pub fn flat_rim(theme: &Theme) -> &'static castle_tokens::ColorToken {
    if quiet_dark(theme) {
        &color::SEP
    } else if crate::system_look::before_tahoe() {
        &color::GLASS_RIM_OPAQUE
    } else {
        &color::GLASS_RIM
    }
}

/// The raised body shared by both shapes: fill, ring, shadow, a quiet hover/selected overlay, and the ink colour.
#[allow(clippy::too_many_arguments)] // the look, the window and app a keyed hover state needs, and the two shapes of content
fn body(
    id: ElementId,
    on: bool,
    speed: f32,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
    content: impl FnOnce(Hsla) -> gpui::AnyElement,
    shape: gpui::Div,
    backdrop: &castle_tokens::ColorToken,
) -> Stateful<gpui::Div> {
    let top = flat_fill(theme);
    let bottom = flat_fill(theme);
    // The overlay: selected holds the selected fill, hover fades in and out on `snappy`.
    let overlay_id = ElementId::from((id.clone(), "overlay"));
    let overlay = div()
        .id(overlay_id.clone())
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .rounded_full();
    let (overlay, hover) = if on {
        (
            overlay.bg(theme.color(&color::LIST_SELECTED)),
            crate::hover_fade::Hover {
                level: 1.0,
                hovered: true,
            },
        )
    } else {
        hover_fade(
            overlay,
            ElementId::from((id.clone(), "fade")),
            theme.color(&color::HOVER),
            speed,
            false,
            window,
            cx,
        )
    };
    // Pressed lies over the raised gradient like hover does, and never replaces it (`Buttons.swift:147-160`).
    let overlay = overlay.active(|s| s.bg(theme.color(&color::FILL2)));
    let glassy = crate::glass::installed(cx);
    // Over glass the label is always full ink, as the Swift toolbar's (`foregroundStyle(p.text)`).
    let ink = if hover.hovered || on || glassy {
        theme.color(&color::TEXT)
    } else {
        theme.color(&color::TEXT2)
    };
    // A keyboard stop: Tab reaches it, Enter and Space press it, and the ring shows while the keyboard moves focus.
    let handle =
        crate::focus_ring::keyed_focus_handle(ElementId::from((id.clone(), "focus")), window, cx);
    let ring = crate::focus_ring::focus_ring(
        ElementId::from((id.clone(), "ring")),
        crate::focus_ring::ring_visible(&handle, false, window, cx),
        size::TOOLBAR_ROUND / 2.0,
        theme,
        window,
        cx,
    );
    // On the Mac the system's glass sits under the button (a native view GPUI shows beneath its own content): the disc, its ring and
    // its shadow are left out, and the hover and press fills below lie over the glass.
    let glass = crate::glass::pane(
        &id,
        crate::glass::GlassLook {
            margin: crate::glass::MARGIN,
            radius: size::TOOLBAR_ROUND / 2.0,
            backdrop: crate::glass::rgba_of(theme.color(backdrop)),
            dark: theme.is_dark(),
            tint: None,
            pressed: false,
        },
        window,
        cx,
    );
    let glass_on = glass.is_some();
    let label_pressed = glass_on && crate::glass::pressed(&id, window, cx);
    let shape = crate::focus_ring::focus_stop(shape.id(id.clone()), &handle);
    let shape = if glass.is_some() {
        crate::glass::track_press(shape, &id, window, cx)
    } else {
        shape
            .bg(linear_gradient(
                180.0,
                linear_color_stop(top, 0.0),
                linear_color_stop(bottom, 1.0),
            ))
            .border(px(size::HAIRLINE))
            .border_color(theme.color(flat_rim(theme)))
            .shadow(raised_shadow(theme.is_dark()))
    };
    shape
        .relative()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .rounded_full()
        .cursor_pointer()
        .children(glass)
        // The quiet layer goes under the label, so hover and press tint the capsule and never the words. Glass takes no such layer:
        // the Swift glass shows hover and press by itself (it swells), and the label dims to 60 % while pressed.
        .when(!glass_on || on, |d| d.child(overlay))
        .child(
            div()
                .flex()
                .items_center()
                .opacity(if label_pressed { 0.6 } else { 1.0 })
                .child(content(ink)),
        )
        .child(crate::tooltip::anchor())
        .child(ring)
}

/// An icon alone in a 36 pt raised circle (the sheet header's "…").
#[allow(clippy::too_many_arguments)]
pub fn toolbar_icon_button(
    id: impl Into<ElementId>,
    name: &'static str,
    tip: impl Into<Tip>,
    on: bool,
    speed: f32,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<gpui::Div> {
    toolbar_icon_button_over(id, name, tip, on, speed, &color::PAGE, theme, window, cx)
}

/// [`toolbar_icon_button`] over another flat fill than the page's (the sidebar's), which the Mac's glass takes as its backdrop.
#[allow(clippy::too_many_arguments)] // the look, the fill behind it, the window and app a keyed hover state needs
pub fn toolbar_icon_button_over(
    id: impl Into<ElementId>,
    name: &'static str,
    tip: impl Into<Tip>,
    on: bool,
    speed: f32,
    backdrop: &castle_tokens::ColorToken,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<gpui::Div> {
    let id: ElementId = id.into();
    let tip = tip.into();
    crate::tooltip::note_icon_only(window, &id.to_string(), Some(&tip));
    body(
        id,
        on,
        speed,
        theme,
        window,
        cx,
        |ink| {
            // `ToolbarIconButtonStyle`: the label is 15 pt regular (`PageToolbar.swift:370`); the sidebar's own toggle 13 pt
            // (`HideSidebarButton`, `Navigation.swift:66`).
            icon(name, GLYPH, ink)
                .point(if name == "panel-left" { 13.0 } else { 15.0 })
                .weight(crate::symbols::Weight::Regular)
                .into_any_element()
        },
        div().size(px(size::TOOLBAR_ROUND)),
        backdrop,
    )
    .tip(tip)
}

/// A raised capsule 36 pt tall that hugs a small icon and a label (the sheet header's branch pill). `label` is already cut to fit.
#[allow(clippy::too_many_arguments)] // the look plus the window and app a keyed hover state needs
pub fn toolbar_label_button(
    id: impl Into<ElementId>,
    icon_name: &'static str,
    label: impl Into<SharedString>,
    on: bool,
    speed: f32,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<gpui::Div> {
    let label: SharedString = label.into();
    body(
        id.into(),
        on,
        speed,
        theme,
        window,
        cx,
        move |ink| {
            text_style(div(), TextStyle::Caption)
                .flex()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .text_color(ink)
                .whitespace_nowrap()
                .child(
                    icon(icon_name, castle_tokens::icon::SMALL, ink)
                        .point(13.0)
                        .weight(crate::symbols::Weight::Medium),
                )
                .child(label)
                .into_any_element()
        },
        div().h(px(size::TOOLBAR_ROUND)).px(px(LABEL_PADDING)),
        &color::PAGE,
    )
}

/// How wide a capsule is with `text_width` points of words: padding, the small icon, the gap, the words, padding.
pub fn label_button_width(text_width: f32) -> f32 {
    LABEL_PADDING * 2.0 + castle_tokens::icon::SMALL + 4.0 + text_width + 2.0
}

/// Craft's bare toolbar button (the strip's right group): no raised body, a 28 pt hit area with a round fill that comes in at once under
/// the pointer and fades out on `snappy` (`.kitBareToolbar()` of the Mac kit). `on` holds the selected fill. `content` draws the glyph
/// (18 pt) in the ink it is given.
pub fn bare_toolbar_button(
    id: impl Into<ElementId>,
    on: bool,
    speed: f32,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
    content: impl FnOnce(Hsla) -> gpui::AnyElement,
) -> Stateful<gpui::Div> {
    let id: ElementId = id.into();
    let handle =
        crate::focus_ring::keyed_focus_handle(ElementId::from((id.clone(), "focus")), window, cx);
    let ring = crate::focus_ring::focus_ring(
        ElementId::from((id.clone(), "ring")),
        crate::focus_ring::ring_visible(&handle, false, window, cx),
        BARE_SIDE / 2.0,
        theme,
        window,
        cx,
    );
    let base = div()
        .id(id.clone())
        .relative()
        .size(px(BARE_SIDE))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .cursor_pointer();
    let base = crate::focus_ring::focus_stop(base, &handle);
    let (base, hover) = if on {
        let (el, hover) = hover_fade(
            base,
            ElementId::from((id.clone(), "fade")),
            gpui::transparent_black(),
            speed,
            false,
            window,
            cx,
        );
        (el.bg(theme.color(&color::LIST_SELECTED)), hover)
    } else {
        hover_fade(
            base,
            ElementId::from((id.clone(), "fade")),
            theme.color(&color::HOVER),
            speed,
            false,
            window,
            cx,
        )
    };
    // Over glass the label is always full ink, as the Swift toolbar's (`foregroundStyle(p.text)`).
    let ink = if hover.hovered || on || crate::glass::installed(cx) {
        theme.color(&color::TEXT)
    } else {
        theme.color(&color::TEXT2)
    };
    let pressed = theme.color(&color::FILL2);
    base.active(move |s| s.bg(pressed))
        .occlude()
        .child(content(ink))
        .child(crate::tooltip::anchor())
        .child(ring)
}

/// The bare toolbar button's hit area and the glyph inside it (`KitLayout.toolbarBareSide`, the glyph is 18 pt).
pub const BARE_SIDE: f32 = 28.0;
pub const BARE_GLYPH: f32 = 18.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_has_no_shadow() {
        assert!(raised_shadow(true).is_empty());
        assert_eq!(raised_shadow(false).len(), 1);
    }
}
