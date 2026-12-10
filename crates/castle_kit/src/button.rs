// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! The kit's one button family: 11 roles x 3 sizes x every state (rest, hover, pressed, on, focused, disabled, loading).
//! Mac twin: `Components/Buttons.swift` (`KitButtonRole`, `KitControlSize`, `KitButtonBody`). Nothing else draws a button.
//!
//! `Large` (a 36 pt control with a 16 pt glyph) is the toolbar's size, offered for every role; the Mac has small and regular only.
//! Hover fills in at once and out on `snappy`; pressed lays the pressed fill; the ring shows only while the keyboard navigates.

use crate::{
    focus_ring::{focus_ring, focus_stop, keyed_focus_handle, ring_visible},
    hover_fade::hover_fade,
    icon,
    interaction::{Interaction, PreviewState},
    reduce_motion::motion,
    status_mark::{breath, frozen_phase, phase_now},
    text_style, Theme, ThemeExt as _,
};
use castle_tokens::{color, icon as icon_size, size, ColorToken, TextStyle, Timing};
use gpui::{
    black, div, linear_color_stop, linear_gradient, point, prelude::*, px, Animation, AnimationExt as _, App, BoxShadow, ClickEvent, CursorStyle, ElementId, Hsla, Rgba, SharedString,
    RenderOnce, Stateful, Window,
};
use std::{rc::Rc, time::Duration};

/// What a button is for (`KitButtonRole`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonRole {
    /// The one main action of a place: an accent capsule with white ink.
    Primary,
    /// A plain action: a quiet filled capsule.
    Secondary,
    /// Text only until hover.
    Quiet,
    /// Something that cannot be undone: red ink on a soft red fill.
    Destructive,
    /// A hairline capsule: a control that reads as a control without a fill.
    Outline,
    /// An icon alone in a hairline circle.
    OutlineIcon,
    /// An icon alone, quiet until hover (radius 6).
    Icon,
    /// An icon alone in a circle on a quiet fill (the sheet header's "+").
    RoundIcon,
    /// The one main action as a round icon (Send, Stop).
    PrimaryIcon,
    /// Craft's toolbar button: an icon alone in a 36 pt raised circle.
    Toolbar,
    /// The toolbar look as a capsule that hugs its icon and text.
    ToolbarLabel,
}

impl ButtonRole {
    pub const ALL: [ButtonRole; 11] = [
        ButtonRole::Primary,
        ButtonRole::Secondary,
        ButtonRole::Quiet,
        ButtonRole::Destructive,
        ButtonRole::Outline,
        ButtonRole::OutlineIcon,
        ButtonRole::Icon,
        ButtonRole::RoundIcon,
        ButtonRole::PrimaryIcon,
        ButtonRole::Toolbar,
        ButtonRole::ToolbarLabel,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            ButtonRole::Primary => "primary",
            ButtonRole::Secondary => "secondary",
            ButtonRole::Quiet => "quiet",
            ButtonRole::Destructive => "destructive",
            ButtonRole::Outline => "outline",
            ButtonRole::OutlineIcon => "outline icon",
            ButtonRole::Icon => "icon",
            ButtonRole::RoundIcon => "round icon",
            ButtonRole::PrimaryIcon => "primary icon",
            ButtonRole::Toolbar => "toolbar",
            ButtonRole::ToolbarLabel => "toolbar label",
        }
    }

    pub const fn is_icon_only(self) -> bool {
        matches!(self, ButtonRole::Icon | ButtonRole::RoundIcon | ButtonRole::PrimaryIcon | ButtonRole::OutlineIcon | ButtonRole::Toolbar)
    }

    pub const fn is_toolbar_family(self) -> bool {
        matches!(self, ButtonRole::Toolbar | ButtonRole::ToolbarLabel)
    }

    pub const fn is_outlined(self) -> bool {
        matches!(self, ButtonRole::Outline | ButtonRole::OutlineIcon | ButtonRole::Toolbar | ButtonRole::ToolbarLabel)
    }
}

/// The sizes (`KitControlSize`, plus the toolbar's large).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonSize {
    Small,
    Regular,
    Large,
}

impl ButtonSize {
    pub const ALL: [ButtonSize; 3] = [ButtonSize::Small, ButtonSize::Regular, ButtonSize::Large];

    pub const fn name(self) -> &'static str {
        match self {
            ButtonSize::Small => "small",
            ButtonSize::Regular => "regular",
            ButtonSize::Large => "large",
        }
    }

    pub const fn height(self) -> f32 {
        match self {
            ButtonSize::Small => size::CONTROL_SMALL,
            ButtonSize::Regular => size::CONTROL_REGULAR,
            ButtonSize::Large => size::TOOLBAR_ROUND,
        }
    }

    /// The circle of a round icon button.
    pub const fn round(self) -> f32 {
        match self {
            ButtonSize::Small => size::CONTROL_SMALL,
            ButtonSize::Regular => size::ROUND_REGULAR,
            ButtonSize::Large => size::TOOLBAR_ROUND,
        }
    }

    pub const fn horizontal(self) -> f32 {
        match self {
            ButtonSize::Small => 8.0,
            ButtonSize::Regular => 12.0,
            ButtonSize::Large => 16.0,
        }
    }

    pub const fn icon(self) -> f32 {
        match self {
            ButtonSize::Small => icon_size::SMALL,
            ButtonSize::Regular => icon_size::REGULAR,
            ButtonSize::Large => icon_size::LARGE,
        }
    }

    pub const fn text(self) -> TextStyle {
        match self {
            ButtonSize::Small => TextStyle::Caption,
            _ => TextStyle::Body,
        }
    }
}

/// The measures of one role at one size, in points (`KitButtonBody.body`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ButtonMetrics {
    pub height: f32,
    /// A fixed width (an icon in a circle or a bare hit area); None hugs the content.
    pub side: Option<f32>,
    /// Never narrower than this (the `icon` role: a square at least).
    pub min_width: Option<f32>,
    pub pad_x: f32,
    pub glyph: f32,
    /// The corner radius; None is a capsule.
    pub radius: Option<f32>,
}

pub fn metrics(role: ButtonRole, size_: ButtonSize, bare: bool) -> ButtonMetrics {
    let bare = bare && role == ButtonRole::Toolbar;
    let height = if bare {
        size::TOOLBAR_BARE
    } else if role.is_toolbar_family() || (role == ButtonRole::Outline && size_ == ButtonSize::Regular) {
        size::TOOLBAR_ROUND
    } else if role == ButtonRole::Outline {
        size_.round()
    } else {
        size_.height()
    };
    let side = if bare {
        Some(size::TOOLBAR_BARE)
    } else {
        match role {
            ButtonRole::Toolbar => Some(size::TOOLBAR_ROUND),
            ButtonRole::RoundIcon | ButtonRole::OutlineIcon => Some(size_.round()),
            ButtonRole::PrimaryIcon => Some(size_.height()),
            _ => None,
        }
    };
    let glyph = if bare {
        size::TOOLBAR_BARE_GLYPH
    } else if role == ButtonRole::Toolbar {
        icon_size::LARGE
    } else {
        size_.icon()
    };
    ButtonMetrics {
        height,
        side,
        min_width: (role == ButtonRole::Icon).then(|| size_.height()),
        pad_x: if role.is_icon_only() { 0.0 } else { size_.horizontal() },
        glyph,
        radius: (role == ButtonRole::Icon).then_some(6.0),
    }
}

/// `from` to `to` by `t` (0 to 1) in straight RGB; a clear `from` borrows the colour of `to` and only grows its alpha.
pub fn blend(from: Hsla, to: Hsla, t: f32) -> Hsla {
    let (a, b): (Rgba, Rgba) = (from.into(), to.into());
    if a.a == 0.0 {
        return Hsla { a: to.a * t, ..to };
    }
    let f = |x: f32, y: f32| x + (y - x) * t;
    Rgba { r: f(a.r, b.r), g: f(a.g, b.g), b: f(a.b, b.b), a: f(a.a, b.a) }.into()
}

fn with_alpha(c: Hsla, a: f32) -> Hsla {
    Hsla { a: c.a * a, ..c }
}

/// The fills of a role: at rest, hovered and pressed (`KitButtonBody.fill`). `on` is the toggle state; `send_disabled` the composer's
/// empty-send look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fills {
    pub rest: Hsla,
    pub hover: Hsla,
    pub pressed: Hsla,
}

pub fn fills(role: ButtonRole, on: bool, send_disabled: bool, theme: &Theme) -> Fills {
    let c = |t: &ColorToken| theme.color(t);
    let clear = gpui::transparent_black();
    let (hover_fill, selected, pressed_fill) = (c(&color::HOVER), c(&color::LIST_SELECTED), c(&color::FILL2));
    match role {
        ButtonRole::PrimaryIcon if send_disabled => Fills { rest: hover_fill, hover: hover_fill, pressed: hover_fill },
        ButtonRole::Primary | ButtonRole::PrimaryIcon => {
            let a = c(&color::ACCENT_FILL);
            Fills { rest: a, hover: with_alpha(a, 0.92), pressed: with_alpha(a, 0.84) }
        }
        ButtonRole::Toolbar | ButtonRole::ToolbarLabel => {
            if on { Fills { rest: selected, hover: selected, pressed: pressed_fill } } else { Fills { rest: clear, hover: hover_fill, pressed: pressed_fill } }
        }
        ButtonRole::RoundIcon => Fills { rest: if on { selected } else { hover_fill }, hover: selected, pressed: pressed_fill },
        ButtonRole::Secondary => Fills { rest: hover_fill, hover: selected, pressed: pressed_fill },
        ButtonRole::Quiet | ButtonRole::Icon | ButtonRole::Outline | ButtonRole::OutlineIcon => {
            if on { Fills { rest: selected, hover: pressed_fill, pressed: selected } } else { Fills { rest: clear, hover: hover_fill, pressed: selected } }
        }
        ButtonRole::Destructive => {
            let d = c(&color::RED);
            Fills { rest: with_alpha(d, 0.11), hover: with_alpha(d, 0.17), pressed: with_alpha(d, 0.24) }
        }
    }
}

/// The ink of a role (`KitButtonBody.ink`).
pub fn ink(role: ButtonRole, hovered: bool, pressed: bool, on: bool, quiet_ink: bool, send_disabled: bool, theme: &Theme) -> Hsla {
    let c = |t: &ColorToken| theme.color(t);
    match role {
        ButtonRole::PrimaryIcon if send_disabled => c(&color::TEXT3),
        ButtonRole::Primary | ButtonRole::PrimaryIcon => gpui::white(),
        ButtonRole::Secondary => c(&color::TEXT),
        ButtonRole::Quiet => c(if hovered || quiet_ink { &color::TEXT } else { &color::TEXT2 }),
        ButtonRole::Destructive => c(&color::RED),
        _ => c(if hovered || pressed || on { &color::TEXT } else { &color::TEXT2 }),
    }
}

/// Light only: the soft shadow under the raised fill (`black.opacity(0.08), radius 1.5, y 0.5`); dark has none.
fn raised_shadow(dark: bool) -> Vec<BoxShadow> {
    if dark {
        return Vec::new();
    }
    vec![BoxShadow { color: Hsla { a: 0.08, ..black() }, offset: point(px(0.0), px(0.5)), blur_radius: px(1.5), spread_radius: px(0.0), inset: false }]
}

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// One button, described then drawn: `Button::new("save", ButtonRole::Primary).label("Save").size(ButtonSize::Regular)` is an element
/// (a `RenderOnce`), so it goes straight into `.child(..)`; `build` draws it where a `Stateful<Div>` is wanted.
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    role: ButtonRole,
    size: ButtonSize,
    label: Option<SharedString>,
    glyph: Option<&'static str>,
    /// A small glyph after the label (a menu button's chevron).
    trailing: Option<&'static str>,
    state: Interaction,
    bare: bool,
    quiet_ink: bool,
    quiet_on_text_edge: bool,
    send_disabled_look: bool,
    fill_row: bool,
    /// With `fill_row`: the label stays in the middle (a stacked sheet's buttons), not at the start (a menu-like row).
    centre_label: bool,
    autofocus: bool,
    on_click: Option<ClickHandler>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>, role: ButtonRole) -> Self {
        Self {
            id: id.into(),
            role,
            size: ButtonSize::Regular,
            label: None,
            glyph: None,
            trailing: None,
            state: Interaction::default(),
            bare: false,
            quiet_ink: false,
            quiet_on_text_edge: false,
            send_disabled_look: false,
            fill_row: false,
            centre_label: false,
            autofocus: false,
            on_click: None,
        }
    }

    pub fn size(mut self, size: ButtonSize) -> Self {
        self.size = size;
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The icon (by name in the icon sheet) of an icon button, or before the label of a text one.
    pub fn glyph(mut self, name: &'static str) -> Self {
        self.glyph = Some(name);
        self
    }

    /// A toggle that is on, or the button of a panel that is open.
    /// A glyph after the label, at the button's glyph size.
    pub fn trailing_glyph(mut self, name: &'static str) -> Self {
        self.trailing = Some(name);
        self
    }

    pub fn on(mut self, on: bool) -> Self {
        self.state.on = on;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.state.disabled = disabled;
        self
    }

    /// Same size, a calm ring with a breathing core instead of the label; disabled.
    pub fn loading(mut self, loading: bool) -> Self {
        self.state.loading = loading;
        self
    }

    /// Forces hover, pressed or focus (gallery and pictures only).
    pub fn forced(mut self, forced: PreviewState) -> Self {
        self.state.forced = forced;
        self
    }

    /// A `Toolbar` button draws bare, like Craft's top-right icons: an 18 pt glyph in a 28 pt hit area, no circle at rest.
    pub fn bare(mut self, bare: bool) -> Self {
        self.bare = bare;
        self
    }

    /// A quiet button draws its label in full ink at rest (inside a quiet banner).
    pub fn quiet_ink(mut self, on: bool) -> Self {
        self.quiet_ink = on;
        self
    }

    /// A quiet button on the text edge: its hover fill and hit area bleed outwards by its own padding.
    pub fn quiet_on_text_edge(mut self, on: bool) -> Self {
        self.quiet_on_text_edge = on;
        self
    }

    /// A disabled `PrimaryIcon` draws as the composer's empty send: a quiet grey disc with a tertiary arrow.
    pub fn send_disabled_look(mut self, on: bool) -> Self {
        self.send_disabled_look = on;
        self
    }

    /// The button fills its row and sets its content at the leading edge (a list of sections, a menu-like column).
    /// Takes the keyboard the first time it is drawn.
    pub fn autofocus(mut self, on: bool) -> Self {
        self.autofocus = on;
        self
    }

    pub fn centre_label(mut self, on: bool) -> Self {
        self.centre_label = on;
        self
    }
    pub fn fill_row(mut self, on: bool) -> Self {
        self.fill_row = on;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    pub fn build(self, window: &mut Window, cx: &mut App) -> Stateful<gpui::Div> {
        let theme = cx.theme();
        let speed = motion(cx).speed;
        let Button { id, role, size, label, glyph, trailing, state, bare, quiet_ink, quiet_on_text_edge, send_disabled_look, fill_row, centre_label, autofocus, on_click } = self;
        let m = metrics(role, size, bare);
        let bare = bare && role == ButtonRole::Toolbar;
        let send_disabled = send_disabled_look && role == ButtonRole::PrimaryIcon && state.disabled && !state.loading;
        let fills = fills(role, state.on, send_disabled, &theme);
        let raised = role.is_toolbar_family() && !bare;
        let radius = m.radius.unwrap_or(m.height / 2.0);

        // The root: size, shape, raised look and the opacity of a disabled control.
        let mut root = div().id(id.clone()).relative().flex_none().flex().flex_row().items_center().justify_center().gap(px(4.0)).h(px(m.height)).px(px(m.pad_x));
        if let Some(side) = m.side {
            root = root.w(px(side));
        }
        if fill_row {
            root = root.w_full();
            if !centre_label {
                root = root.justify_start();
            }
        }
        if let Some(min) = m.min_width {
            root = root.min_w(px(min));
        }
        root = if m.radius.is_some() { root.rounded(px(radius)) } else { root.rounded_full() };
        if raised {
            root = root
                .bg(linear_gradient(180.0, linear_color_stop(theme.color(&color::GLASS_OPAQUE), 0.0), linear_color_stop(theme.color(&color::GLASS_OPAQUE), 1.0)))
                .shadow(raised_shadow(theme.is_dark()));
        }
        if role.is_outlined() && !bare {
            let (edge, width) = if role.is_toolbar_family() { (color::GLASS_RIM, size::HAIRLINE) } else { (color::SEP, 1.0) };
            root = root.border(px(width)).border_color(theme.color(&edge));
        }
        // The empty send keeps full opacity: its quiet grey disc is the composer's resting look (`Buttons.swift:168`).
        root = root.opacity(if send_disabled { 1.0 } else { state.opacity() });
        if quiet_on_text_edge && role == ButtonRole::Quiet {
            root = root.mx(px(-m.pad_x));
        }

        // The fill: a layer under the label for the raised look, else the root's own background. Hover in at once, out on `snappy`.
        let fade_key = ElementId::from((id.clone(), "fade"));
        let (root, hovered, level) = if raised {
            let layer = div().id(ElementId::from((id.clone(), "layer"))).absolute().top_0().left_0().size_full().rounded_full();
            let (layer, hover) = hover_fade(layer, fade_key, gpui::transparent_black(), speed, state.forced.hovered && !state.is_disabled(), window, cx);
            let shown = if state.forced.pressed { fills.pressed } else { blend(fills.rest, fills.hover, hover.level) };
            let layer = if state.is_disabled() { layer.bg(shown) } else { layer.bg(shown).active(move |s| s.bg(fills.pressed)) };
            (root.child(layer), hover.hovered && !state.is_disabled(), hover.level)
        } else {
            let (root, hover) = hover_fade(root, fade_key, gpui::transparent_black(), speed, state.forced.hovered && !state.is_disabled(), window, cx);
            let shown = if state.forced.pressed { fills.pressed } else { blend(fills.rest, fills.hover, if state.is_disabled() { 0.0 } else { hover.level }) };
            let root = root.bg(shown);
            let root = if state.is_disabled() { root } else { root.active(move |s| s.bg(fills.pressed)) };
            (root, hover.hovered && !state.is_disabled(), hover.level)
        };
        let _ = level;
        let pressed = state.forced.pressed;
        let text_ink = ink(role, hovered, pressed, state.on, quiet_ink, send_disabled, &theme);

        // The content: icon and label, hidden (not removed) while loading so the size never changes.
        let mut content = div().flex().flex_row().items_center().when(!fill_row || centre_label, |d| d.justify_center()).gap(px(4.0)).text_color(text_ink).opacity(if state.loading { 0.0 } else { 1.0 });
        if let Some(name) = glyph {
            content = content.child(icon(name, m.glyph, text_ink));
        }
        if let Some(label) = label.filter(|_| !role.is_icon_only()) {
            let style = if role == ButtonRole::Primary && size != ButtonSize::Small { TextStyle::BodyMedium } else { size.text() };
            content = content.child(text_style(div(), style).whitespace_nowrap().child(label));
        }
        if let Some(name) = trailing {
            content = content.child(icon(name, m.glyph, text_ink));
        }
        let mut root = root.child(content);
        if state.loading {
            root = root.child(loading_mark(ElementId::from((id.clone(), "loading")), m.glyph, text_ink));
        }

        // Focus: a Tab stop (not while disabled), and the ring while the keyboard navigates.
        let handle = keyed_focus_handle(ElementId::from((id.clone(), "focus")), window, cx);
        if autofocus && !state.is_disabled() {
            // Takes the keyboard once, when it first appears (a sheet's first focus).
            let done = window.use_keyed_state(ElementId::from((id.clone(), "autofocus")), cx, |_, _| false);
            if !*done.read(cx) {
                done.update(cx, |d, _| *d = true);
                handle.focus(window, cx);
            }
        }
        let focused = !state.is_disabled() && ring_visible(&handle, state.forced.focused, window, cx);
        let ring = focus_ring(ElementId::from((id.clone(), "ring")), focused, radius, &theme, window, cx);
        let mut root = if state.is_disabled() { root.cursor(CursorStyle::Arrow) } else { focus_stop(root, &handle).cursor(CursorStyle::PointingHand) };
        if let (Some(handler), false) = (on_click, state.is_disabled()) {
            root = root.on_click(move |e, w, cx| handler(e, w, cx));
        }
        root.child(ring).child(crate::tooltip::anchor())
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.build(window, cx)
    }
}

/// The loading mark: a calm ring with a core that breathes slowly, centred over the button (`WorkingArc`).
fn loading_mark(id: ElementId, glyph: f32, tint: Hsla) -> gpui::Div {
    let d = glyph.max(12.0);
    let ring = div().size(px(d)).flex().items_center().justify_center().rounded_full().border(px((d / 8.0).max(1.5))).border_color(with_alpha(tint, 0.85));
    let core = div().size(px(d * 0.5)).rounded_full();
    let core = if let Some(p) = frozen_phase() {
        core.bg(with_alpha(tint, 0.2 + 0.5 * breath(p))).into_any_element()
    } else if !crate::reduce_motion::continuous_motion_allowed() {
        core.bg(with_alpha(tint, 0.45)).into_any_element()
    } else {
        let period = Duration::from_secs_f32(Timing::WORKING_PULSE);
        core.bg(with_alpha(tint, 0.2))
            .with_animation(id, Animation::new(period).repeat().with_max_fps(20.0), move |c, _| c.bg(with_alpha(tint, 0.2 + 0.5 * breath(phase_now(period.as_secs_f32())))))
            .into_any_element()
    };
    div().absolute().top_0().left_0().size_full().flex().items_center().justify_center().child(ring.child(core))
}

#[cfg(test)]
mod tests {
    use super::*;
    use castle_tokens::Appearance;

    #[test]
    fn heights_follow_the_mac_rules() {
        let h = |r, s| metrics(r, s, false).height;
        assert_eq!((h(ButtonRole::Primary, ButtonSize::Small), h(ButtonRole::Primary, ButtonSize::Regular), h(ButtonRole::Primary, ButtonSize::Large)), (24.0, 28.0, 36.0));
        assert_eq!(h(ButtonRole::Outline, ButtonSize::Regular), 36.0, "an outline capsule is as tall as the toolbar circle");
        assert_eq!(h(ButtonRole::Outline, ButtonSize::Small), 24.0);
        assert_eq!(h(ButtonRole::Toolbar, ButtonSize::Small), 36.0, "toolbar is always 36");
        assert_eq!(h(ButtonRole::ToolbarLabel, ButtonSize::Small), 36.0);
        assert_eq!(metrics(ButtonRole::Toolbar, ButtonSize::Regular, true).height, 28.0);
    }

    #[test]
    fn round_icons_are_32_regular_and_24_small() {
        let side = |r, s| metrics(r, s, false).side;
        assert_eq!(side(ButtonRole::RoundIcon, ButtonSize::Regular), Some(32.0));
        assert_eq!(side(ButtonRole::RoundIcon, ButtonSize::Small), Some(24.0));
        assert_eq!(side(ButtonRole::OutlineIcon, ButtonSize::Regular), Some(32.0));
        assert_eq!(side(ButtonRole::PrimaryIcon, ButtonSize::Regular), Some(28.0), "the disc is the control's height");
        assert_eq!(side(ButtonRole::Toolbar, ButtonSize::Regular), Some(36.0));
        assert_eq!(side(ButtonRole::Primary, ButtonSize::Regular), None);
        assert_eq!(metrics(ButtonRole::Toolbar, ButtonSize::Regular, true).side, Some(28.0));
        assert_eq!(metrics(ButtonRole::Toolbar, ButtonSize::Regular, true).glyph, 18.0);
        assert_eq!(metrics(ButtonRole::Toolbar, ButtonSize::Regular, false).glyph, 16.0);
    }

    #[test]
    fn only_the_icon_role_has_a_control_radius_and_text_roles_pad_at_the_sides() {
        assert_eq!(metrics(ButtonRole::Icon, ButtonSize::Small, false).radius, Some(6.0));
        assert_eq!(metrics(ButtonRole::Secondary, ButtonSize::Small, false).radius, None);
        assert_eq!(metrics(ButtonRole::Secondary, ButtonSize::Small, false).pad_x, 8.0);
        assert_eq!(metrics(ButtonRole::Secondary, ButtonSize::Regular, false).pad_x, 12.0);
        assert_eq!(metrics(ButtonRole::Icon, ButtonSize::Regular, false).pad_x, 0.0);
        assert_eq!(metrics(ButtonRole::Icon, ButtonSize::Regular, false).min_width, Some(28.0));
    }

    #[test]
    fn eleven_roles_with_unique_names() {
        let mut names: Vec<_> = ButtonRole::ALL.iter().map(|r| r.name()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 11);
    }

    #[test]
    fn fills_step_up_from_rest_to_hover_to_pressed() {
        let t = Theme::new(Appearance::Light);
        let f = fills(ButtonRole::Primary, false, false, &t);
        assert!((f.hover.a - 0.92).abs() < 1e-5 && (f.pressed.a - 0.84).abs() < 1e-5 && f.rest.a == 1.0);
        let d = fills(ButtonRole::Destructive, false, false, &t);
        assert_eq!((d.rest.a, d.hover.a, d.pressed.a), (0.11, 0.17, 0.24));
        let q = fills(ButtonRole::Quiet, false, false, &t);
        assert_eq!(q.rest.a, 0.0);
        assert!(q.hover.a > 0.0 && q.pressed.a > q.hover.a);
        // On: the selected fill stays, a hover steps to the pressed fill.
        let on = fills(ButtonRole::Icon, true, false, &t);
        assert_eq!(on.rest, t.color(&color::LIST_SELECTED));
        assert_eq!(on.hover, t.color(&color::FILL2));
        let s = fills(ButtonRole::Secondary, false, false, &t);
        assert_eq!((s.rest, s.hover, s.pressed), (t.color(&color::HOVER), t.color(&color::LIST_SELECTED), t.color(&color::FILL2)));
        let send = fills(ButtonRole::PrimaryIcon, false, true, &t);
        assert_eq!(send.rest, t.color(&color::HOVER), "the empty send is a quiet disc");
    }

    #[test]
    fn ink_is_white_on_primary_and_red_on_destructive() {
        let t = Theme::new(Appearance::Dark);
        assert_eq!(ink(ButtonRole::Primary, false, false, false, false, false, &t), gpui::white());
        assert_eq!(ink(ButtonRole::Destructive, false, false, false, false, false, &t), t.color(&color::RED));
        assert_eq!(ink(ButtonRole::Quiet, false, false, false, false, false, &t), t.color(&color::TEXT2));
        assert_eq!(ink(ButtonRole::Quiet, true, false, false, false, false, &t), t.color(&color::TEXT));
        assert_eq!(ink(ButtonRole::Quiet, false, false, false, true, false, &t), t.color(&color::TEXT), "quiet ink at rest");
        assert_eq!(ink(ButtonRole::Icon, false, false, true, false, false, &t), t.color(&color::TEXT), "on is full ink");
        assert_eq!(ink(ButtonRole::PrimaryIcon, false, false, false, false, true, &t), t.color(&color::TEXT3));
    }

    #[test]
    fn blend_grows_the_alpha_of_a_clear_fill_and_mixes_a_solid_one() {
        let clear = gpui::transparent_black();
        let to = Hsla { h: 0.5, s: 0.5, l: 0.5, a: 0.4 };
        assert_eq!(blend(clear, to, 0.5).a, 0.2);
        assert_eq!(blend(clear, to, 0.0).a, 0.0);
        let a = gpui::white();
        let b = gpui::black();
        assert!((blend(a, b, 0.5).l - 0.5).abs() < 0.02);
    }
}
