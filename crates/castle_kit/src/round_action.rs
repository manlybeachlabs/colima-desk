// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! The round Send / Stop disc of the chat bar and round icon buttons. Mac twin: `RoundActionLook` in `ChatBarView.swift` and the
//! `.icon` and `.roundIcon` roles of `Buttons.swift`.

use crate::{hover_fade::hover_fade, icon, spring_config, Theme};

use castle_tokens::{color, size, Spring};
use gpui::{
    div, prelude::*, px, AnimationExt, App, Div, ElementId, Hsla, IntoElement, SharedString,
    SpringAnimation, Stateful, Window,
};

/// How the disc reads: Send in strong ink when there is something to send, a quiet disc when there is not (the disc stays, only the
/// glyph fades to 40 %, as a disabled button's label), Stop as a calm grey disc with a square.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoundLook {
    Send,
    Idle,
    Stop,
}

/// The disc (`.icon` button, regular: 28 pt).
pub const ROUND_SIZE: f32 = size::CONTROL_REGULAR;
/// The paperclip's round button (`.roundIcon`, small: 24 pt).
pub const ROUND_ICON_SIZE: f32 = size::CONTROL_SMALL;
/// A disabled control's opacity (`Buttons.swift`).
pub const DISABLED_OPACITY: f32 = castle_tokens::DISABLED_OPACITY;

fn fill_of(look: RoundLook) -> &'static castle_tokens::ColorToken {
    match look {
        RoundLook::Send => &color::ACCENT_FILL,
        RoundLook::Idle => &color::HOVER,
        RoundLook::Stop => &color::LIST_SELECTED,
    }
}

fn ink_of(look: RoundLook) -> &'static castle_tokens::ColorToken {
    match look {
        RoundLook::Send => &color::ACCENT_INK,
        RoundLook::Idle => &color::TEXT3,
        RoundLook::Stop => &color::TEXT,
    }
}

fn opacity_of(look: RoundLook) -> f32 {
    if look == RoundLook::Idle {
        DISABLED_OPACITY
    } else {
        1.0
    }
}

/// A colour between two (straight in RGBA, which is how the Mac blends a fill that changes).
pub fn lerp_color(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let (a, b) = (a.to_rgb(), b.to_rgb());
    let mix = |x: f32, y: f32| x + (y - x) * t;
    Hsla::from(gpui::Rgba {
        r: mix(a.r, b.r),
        g: mix(a.g, b.g),
        b: mix(a.b, b.b),
        a: mix(a.a, b.a),
    })
}

/// The glyph of a look: a 12 pt semibold arrow, or a filled square for Stop.
fn glyph(look: RoundLook, ink: Hsla, scale: f32) -> gpui::AnyElement {
    match look {
        RoundLook::Stop => centred_in(ROUND_SIZE, 10.0, scale, |s| {
            div()
                .size(px(s))
                .rounded(px(crate::pixel::snap(1.0, scale)))
                .bg(ink)
                .into_any_element()
        }),
        // `arrow.up` 12 pt semibold: ink 9.5 x 11 pt (a Lucide arrow at 12 is 8 x 8 and thin).
        _ => centred_in(ROUND_SIZE, 14.0, scale, |s| {
            icon("arrow-up-bold", s, ink)
                .point(12.0)
                .weight(crate::symbols::Weight::Semibold)
                .into_any_element()
        }),
    }
}

/// A part of `size` points centred in a `container` disc on the device grid (P-M5): whole device pixels of the container's parity,
/// placed by the same rule on both axes, so the gap is the same on every side at 125 %, 150 % and 175 %. A flex-centred fractional
/// box would land on half pixels. `make` draws the part at the snapped size.
pub(crate) fn centred_in(
    container: f32,
    size: f32,
    scale: f32,
    make: impl FnOnce(f32) -> gpui::AnyElement,
) -> gpui::AnyElement {
    let s = crate::pixel::fit_parity(size, container, scale);
    let at = crate::pixel::centre_offset(container, s, scale);
    div()
        .absolute()
        .left(px(at))
        .top(px(at))
        .size(px(s))
        .child(make(s))
        .into_any_element()
}

/// A hover layer over a button's whole face: it appears at once on hover, fades out on `snappy` (M31) and takes `pressed` while the
/// button is held down (N47, `Buttons.swift:193`). Put it first in the button, under the glyph. Returns the layer and how strong the
/// hover is now (0 to 1), so the glyph can warm from its quiet ink to full ink in step.
#[allow(clippy::too_many_arguments)]
pub(crate) fn hover_layer(
    key: SharedString,
    fill: Hsla,
    pressed: Hsla,
    radius: Option<f32>,
    speed: f32,
    window: &mut Window,
    cx: &mut App,
) -> (Stateful<Div>, f32) {
    let layer = div().id(key.clone()).absolute().inset_0();
    let layer = match radius {
        Some(r) => layer.rounded(px(r)),
        None => layer.rounded_full(),
    };
    let (layer, hover) = hover_fade(layer, key, fill, speed, false, window, cx);
    (layer.active(move |s| s.bg(pressed)), hover.level)
}

/// The disc. `from` is the look it had a moment ago and `seq` counts look changes: when `from` is set the fill and the glyph
/// colour move from the old look to this one on the snappy spring (`.kitAnimation(.snappy, value: look)`). Hover adds the
/// `groundHover` overlay of the `.icon` button on Send and Stop.
#[allow(clippy::too_many_arguments)]
pub fn round_action(
    id: impl Into<ElementId>,
    look: RoundLook,
    from: Option<RoundLook>,
    seq: u32,
    speed: f32,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<gpui::Div> {
    let id: ElementId = id.into();
    let (fill, ink) = (theme.color(fill_of(look)), theme.color(ink_of(look)));
    let base = div()
        .id(id.clone())
        .relative()
        .size(px(ROUND_SIZE))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .when(look != RoundLook::Idle, |d| d.cursor_pointer());
    // The disc (solid in every look) and the glyph (the only part that dims) are two layers, so only the glyph fades (N24).
    let disc = div().absolute().inset_0().rounded_full();
    let mark = div()
        .absolute()
        .inset_0()
        .child(glyph(look, ink, window.scale_factor()));
    let (disc, mark) = match from.filter(|f| *f != look) {
        Some(old) => {
            let (old_fill, old_opacity, new_opacity) =
                (theme.color(fill_of(old)), opacity_of(old), opacity_of(look));
            let spring = |name: &str| {
                (
                    SharedString::from(format!("{id}-{name}-{seq}")),
                    SpringAnimation::new(spring_config(Spring::Snappy, speed))
                        .to(1.0)
                        .from(0.0),
                )
            };
            let (disc_id, disc_spring) = spring("disc");
            let (mark_id, mark_spring) = spring("glyph");
            (
                disc.with_spring(disc_id, disc_spring, move |d, t: f32| {
                    d.bg(lerp_color(old_fill, fill, t.clamp(0.0, 1.0)))
                })
                .into_any_element(),
                mark.with_spring(mark_id, mark_spring, move |d, t: f32| {
                    d.opacity(old_opacity + (new_opacity - old_opacity) * t.clamp(0.0, 1.0))
                })
                .into_any_element(),
            )
        }
        None => (
            disc.bg(fill).into_any_element(),
            mark.opacity(opacity_of(look)).into_any_element(),
        ),
    };
    let base = base.child(disc);
    if look == RoundLook::Idle {
        return base.child(mark);
    }
    // Hover and press are the `.icon` button's fills laid over the disc (`groundHover`, then `groundSelected` while held).
    let (layer, _) = hover_layer(
        SharedString::from(format!("{id}-hover")),
        theme.color(&color::HOVER),
        theme.color(&color::LIST_SELECTED),
        None,
        speed,
        window,
        cx,
    );
    base.child(layer).child(mark)
}

/// A round button that holds a quiet icon (the paperclip): a 24 pt disc with the `groundHover` fill, `groundSelected` on hover
/// and while its menu is open, a 12 pt icon in secondary ink (ink on hover and while open).
#[allow(clippy::too_many_arguments)]
pub fn round_icon_button(
    id: impl Into<ElementId>,
    name: &'static str,
    open: bool,
    speed: f32,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<gpui::Div> {
    let id: ElementId = id.into();
    let (rest, lit) = (
        theme.color(&color::HOVER),
        theme.color(&color::LIST_SELECTED),
    );
    let (quiet, ink) = (theme.color(&color::TEXT2), theme.color(&color::TEXT));
    // `roundIcon`: groundHover at rest; groundSelected replaces it (not laid over it) on hover or while open; groundPressed while held.
    let base = div()
        .id(id.clone())
        .relative()
        .size(px(ROUND_ICON_SIZE))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .cursor_pointer();
    let (base, hover) = hover_fade(
        base,
        ElementId::from((id.clone(), "fade")),
        gpui::transparent_black(),
        speed,
        false,
        window,
        cx,
    );
    let level = if open { 1.0 } else { hover.level };
    // The glyph is 14 pt so its ink is 12 x 13 pt like the Mac's `paperclip` at 12 pt medium.
    let glyph = centred_in(ROUND_ICON_SIZE, 14.0, window.scale_factor(), |s| {
        icon(name, s, lerp_color(quiet, ink, level))
            .point(12.0)
            .weight(crate::symbols::Weight::Medium)
            .into_any_element()
    });
    base.bg(lerp_color(rest, lit, level))
        .active(|s| s.bg(theme.color(&color::FILL2)))
        .child(div().absolute().inset_0().child(glyph))
}
