// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! The kit's one button family: Colima Desk's roles x 3 sizes x every state (rest, hover, pressed, on, focused, disabled, loading).
//! Swift twin: `CastleButtonStyle` (`Sources/CastleDesign/Components.swift:85-147`): `CastleButtonKind` primary, secondary, plain,
//! destructive and destructiveSolid; `CastleButtonSize` regular (30 pt), big (36 pt), the 40 pt round action, the 30 pt control circle.
//! Nothing else draws a button. Hover fills in at once and out on `snappy`; pressed lays the pressed fill (the Swift app scales to
//! 0.97 and darkens by 0.05); the ring shows only while the keyboard navigates.

use crate::{
    focus_ring::{focus_ring, focus_stop, keyed_focus_handle, ring_visible},
    hover_fade::hover_fade,
    icon,
    interaction::{Interaction, PreviewState},
    reduce_motion::motion,
    status_mark::{breath, frozen_phase, phase_now},
    text_style, Theme, ThemeExt as _, Tip, TipExt as _,
};
use castle_tokens::{color, icon as icon_size, size, ColorToken, TextStyle, Timing};
use gpui::{
    div, prelude::*, px, Animation, AnimationExt as _, App, ClickEvent, CursorStyle, ElementId,
    Hsla, RenderOnce, Rgba, SharedString, Stateful, Window,
};
use std::{rc::Rc, time::Duration};

/// What a button is for (`CastleButtonKind`, plus the icon roles).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonRole {
    /// The one main action of a place: the accent fill with white ink (`accentFill`, `accentInk`).
    Primary,
    /// A plain action: a quiet filled capsule (`fill`, `text`).
    Secondary,
    /// Text only: the link colour on nothing (`.plain`).
    Plain,
    /// Something that cannot be undone: red ink on a soft red fill (`redBg`, `redInk`).
    Destructive,
    /// The same, as the confirming button: a solid red fill with white ink (`.destructiveSolid`).
    DestructiveSolid,
    /// An icon alone, quiet until hover (radius 8, the control radius).
    Icon,
    /// An icon alone in a 30 pt circle on the fill (`controlIcon`).
    RoundIcon,
    /// The toolbar's round action: a 40 pt glass circle (`bigIcon`, `compactIcon`; `RoundActionGlass`).
    Toolbar,
}

impl ButtonRole {
    pub const ALL: [ButtonRole; 8] = [
        ButtonRole::Primary,
        ButtonRole::Secondary,
        ButtonRole::Plain,
        ButtonRole::Destructive,
        ButtonRole::DestructiveSolid,
        ButtonRole::Icon,
        ButtonRole::RoundIcon,
        ButtonRole::Toolbar,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            ButtonRole::Primary => "primary",
            ButtonRole::Secondary => "secondary",
            ButtonRole::Plain => "plain",
            ButtonRole::Destructive => "destructive",
            ButtonRole::DestructiveSolid => "destructive solid",
            ButtonRole::Icon => "icon",
            ButtonRole::RoundIcon => "round icon",
            ButtonRole::Toolbar => "toolbar round",
        }
    }

    pub const fn is_icon_only(self) -> bool {
        matches!(
            self,
            ButtonRole::Icon | ButtonRole::RoundIcon | ButtonRole::Toolbar
        )
    }

    /// The toolbar's glass circle: a rim and the glass fill, like `RoundActionGlass`.
    pub const fn is_toolbar_family(self) -> bool {
        matches!(self, ButtonRole::Toolbar)
    }
}

/// The sizes: small is a sheet footer button (24 pt), regular a control (30 pt), large a prominent button (36 pt).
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
            ButtonSize::Large => size::PRIMARY,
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

    /// Side padding: 12 in a sheet footer (`CastleSpace.m`), 16 (`l`) for a control, 24 (`xl`) for a prominent button.
    pub const fn horizontal(self) -> f32 {
        match self {
            ButtonSize::Small => 12.0,
            ButtonSize::Regular => 16.0,
            ButtonSize::Large => 24.0,
        }
    }

    pub const fn icon(self) -> f32 {
        match self {
            ButtonSize::Small => icon_size::SMALL,
            ButtonSize::Regular => icon_size::REGULAR,
            ButtonSize::Large => icon_size::LARGE,
        }
    }

    /// Every button is body, medium (`Components.swift:131`).
    pub const fn text(self) -> TextStyle {
        TextStyle::BodyMedium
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

pub fn metrics(role: ButtonRole, size_: ButtonSize) -> ButtonMetrics {
    let height = match role {
        ButtonRole::Toolbar => size::TOOLBAR_ROUND,
        ButtonRole::RoundIcon => size::ROUND_REGULAR,
        _ => size_.height(),
    };
    let side = match role {
        ButtonRole::Toolbar => Some(size::TOOLBAR_ROUND),
        ButtonRole::RoundIcon => Some(size::ROUND_REGULAR),
        _ => None,
    };
    let glyph = if role == ButtonRole::Toolbar {
        icon_size::LARGE
    } else {
        size_.icon()
    };
    ButtonMetrics {
        height,
        side,
        min_width: (role == ButtonRole::Icon).then(|| size_.height()),
        pad_x: if role.is_icon_only() {
            0.0
        } else {
            size_.horizontal()
        },
        glyph,
        radius: (role == ButtonRole::Icon).then_some(castle_tokens::metrics::RADIUS_CONTROL),
    }
}

/// `from` to `to` by `t` (0 to 1) in straight RGB; a clear `from` borrows the colour of `to` and only grows its alpha.
pub fn blend(from: Hsla, to: Hsla, t: f32) -> Hsla {
    let (a, b): (Rgba, Rgba) = (from.into(), to.into());
    if a.a == 0.0 {
        return Hsla { a: to.a * t, ..to };
    }
    let f = |x: f32, y: f32| x + (y - x) * t;
    Rgba {
        r: f(a.r, b.r),
        g: f(a.g, b.g),
        b: f(a.b, b.b),
        a: f(a.a, b.a),
    }
    .into()
}

fn with_alpha(c: Hsla, a: f32) -> Hsla {
    Hsla { a: c.a * a, ..c }
}

/// The fills of a role: at rest, hovered and pressed (`colors()` in `CastleButtonStyle`, `Components.swift:117-125`). `on` is the toggle
/// state. A pressed button is the pressed colour; the Swift app also scales and darkens it, which the element does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fills {
    pub rest: Hsla,
    pub hover: Hsla,
    pub pressed: Hsla,
}

pub fn fills(role: ButtonRole, on: bool, disabled: bool, theme: &Theme) -> Fills {
    let c = |t: &ColorToken| theme.color(t);
    let clear = gpui::transparent_black();
    let (hover_fill, selected, pressed_fill) =
        (c(&color::HOVER), c(&color::LIST_SELECTED), c(&color::FILL2));
    match role {
        // A disabled primary keeps its place: `fill2` with `text3` ink (`Components.swift:119`).
        ButtonRole::Primary if disabled => Fills {
            rest: pressed_fill,
            hover: pressed_fill,
            pressed: pressed_fill,
        },
        ButtonRole::Primary => {
            let a = c(&color::ACCENT_FILL);
            Fills {
                rest: a,
                hover: with_alpha(a, 0.92),
                pressed: with_alpha(a, 0.84),
            }
        }
        ButtonRole::DestructiveSolid => {
            let a = c(&color::RED);
            Fills {
                rest: a,
                hover: with_alpha(a, 0.92),
                pressed: with_alpha(a, 0.84),
            }
        }
        // The round action's glass, drawn opaque (`RoundActionGlass` in a static render).
        ButtonRole::Toolbar => {
            let g = c(&color::GLASS_OPAQUE);
            let tint = c(&color::HOVER);
            Fills {
                rest: if on { selected } else { g },
                hover: blend(g, tint, 1.0),
                pressed: blend(g, pressed_fill, 1.0),
            }
        }
        ButtonRole::RoundIcon => Fills {
            rest: c(&color::FILL),
            hover: hover_fill,
            pressed: pressed_fill,
        },
        ButtonRole::Secondary => Fills {
            rest: c(&color::FILL),
            hover: with_alpha(c(&color::FILL), 1.35),
            pressed: pressed_fill,
        },
        ButtonRole::Plain | ButtonRole::Icon => {
            if on {
                Fills {
                    rest: selected,
                    hover: pressed_fill,
                    pressed: selected,
                }
            } else {
                Fills {
                    rest: clear,
                    hover: hover_fill,
                    pressed: selected,
                }
            }
        }
        ButtonRole::Destructive => {
            let d = c(&color::RED_BG);
            Fills {
                rest: d,
                hover: with_alpha(d, 1.4),
                pressed: with_alpha(d, 1.9),
            }
        }
    }
}

/// The ink of a role (`colors()`, `Components.swift:117-125`).
pub fn ink(
    role: ButtonRole,
    hovered: bool,
    pressed: bool,
    on: bool,
    quiet_ink: bool,
    disabled: bool,
    theme: &Theme,
) -> Hsla {
    let c = |t: &ColorToken| theme.color(t);
    match role {
        ButtonRole::Primary if disabled => c(&color::TEXT3),
        ButtonRole::Primary => c(&color::ACCENT_INK),
        ButtonRole::DestructiveSolid => gpui::white(),
        ButtonRole::Secondary | ButtonRole::RoundIcon | ButtonRole::Toolbar => c(&color::TEXT),
        ButtonRole::Plain => c(&color::LINK),
        ButtonRole::Destructive => c(&color::RED_INK),
        ButtonRole::Icon => c(if hovered || pressed || on || quiet_ink {
            &color::TEXT
        } else {
            &color::TEXT2
        }),
    }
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
    quiet_ink: bool,
    quiet_on_text_edge: bool,
    fill_row: bool,
    /// With `fill_row`: the label stays in the middle (a stacked sheet's buttons), not at the start (a menu-like row).
    centre_label: bool,
    autofocus: bool,
    on_click: Option<ClickHandler>,
    tip: Option<Tip>,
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
            quiet_ink: false,
            quiet_on_text_edge: false,
            fill_row: false,
            centre_label: false,
            autofocus: false,
            on_click: None,
            tip: None,
        }
    }

    /// The tooltip of a button that shows only an icon: what it does in plain words ("Follow new lines: on"), and its shortcut. A button
    /// with its words in view shows no tooltip; one with no label and a glyph (or an icon role) must have these words, or it is listed
    /// by [`crate::tooltip::icon_only_without_tip`], which the test of every page fails on. An icon role with a `label` falls back to it.
    pub fn tip(mut self, tip: impl Into<Tip>) -> Self {
        self.tip = Some(tip.into());
        self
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

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    pub fn build(self, window: &mut Window, cx: &mut App) -> Stateful<gpui::Div> {
        let theme = cx.theme();
        let speed = motion(cx).speed;
        let Button {
            id,
            role,
            size,
            label,
            glyph,
            trailing,
            state,
            quiet_ink,
            quiet_on_text_edge,
            fill_row,
            centre_label,
            autofocus,
            on_click,
            tip,
        } = self;
        // A button that shows only its icon says what it does on hover; one with no words for it is listed for the audit.
        let icon_only = glyph.is_some() && (label.is_none() || role.is_icon_only());
        let tip = if icon_only {
            let tip = tip.or_else(|| label.clone().map(Tip::new));
            crate::tooltip::note_icon_only(window, &id.to_string(), tip.as_ref());
            tip.filter(|t| !t.is_empty())
        } else {
            None
        };
        let m = metrics(role, size);
        // A disabled primary swaps its colours and stays at full opacity; every other disabled button is at 0.45 (`Components.swift:106`).
        let own_disabled_look = role == ButtonRole::Primary && state.disabled && !state.loading;
        let fills = fills(role, state.on, own_disabled_look, &theme);
        let raised = role.is_toolbar_family();
        let radius = m.radius.unwrap_or(m.height / 2.0);

        // The root: size, shape, raised look and the opacity of a disabled control.
        let mut root = div()
            .id(id.clone())
            .relative()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(4.0))
            .h(px(m.height))
            .px(px(m.pad_x));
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
        root = if m.radius.is_some() {
            root.rounded(px(radius))
        } else {
            root.rounded_full()
        };
        if raised {
            root = root.bg(theme.color(&color::GLASS_OPAQUE));
        }
        if role.is_toolbar_family() {
            // The rim of glass: a hairline, 1.5 pt in the text colour under Increase Contrast (`Theme.swift:75-77`).
            let width = if theme.increased_contrast {
                size::CONTRAST_GLASS_RIM
            } else {
                size::HAIRLINE
            };
            root = root
                .border(px(width))
                .border_color(theme.color(&color::GLASS_RIM_OPAQUE));
        }
        root = root.opacity(if own_disabled_look {
            1.0
        } else {
            state.opacity()
        });
        if quiet_on_text_edge && role == ButtonRole::Plain {
            root = root.mx(px(-m.pad_x));
        }

        // The fill: a layer under the label for the raised look, else the root's own background. Hover in at once, out on `snappy`.
        let fade_key = ElementId::from((id.clone(), "fade"));
        let (root, hovered, level) = if raised {
            let layer = div()
                .id(ElementId::from((id.clone(), "layer")))
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .rounded_full();
            let (layer, hover) = hover_fade(
                layer,
                fade_key,
                gpui::transparent_black(),
                speed,
                state.forced.hovered && !state.is_disabled(),
                window,
                cx,
            );
            let shown = if state.forced.pressed {
                fills.pressed
            } else {
                blend(fills.rest, fills.hover, hover.level)
            };
            let layer = if state.is_disabled() {
                layer.bg(shown)
            } else {
                layer.bg(shown).active(move |s| s.bg(fills.pressed))
            };
            (
                root.child(layer),
                hover.hovered && !state.is_disabled(),
                hover.level,
            )
        } else {
            let (root, hover) = hover_fade(
                root,
                fade_key,
                gpui::transparent_black(),
                speed,
                state.forced.hovered && !state.is_disabled(),
                window,
                cx,
            );
            let shown = if state.forced.pressed {
                fills.pressed
            } else {
                blend(
                    fills.rest,
                    fills.hover,
                    if state.is_disabled() {
                        0.0
                    } else {
                        hover.level
                    },
                )
            };
            let root = root.bg(shown);
            let root = if state.is_disabled() {
                root
            } else {
                root.active(move |s| s.bg(fills.pressed))
            };
            (root, hover.hovered && !state.is_disabled(), hover.level)
        };
        let _ = level;
        let pressed = state.forced.pressed;
        let text_ink = ink(
            role,
            hovered,
            pressed,
            state.on,
            quiet_ink,
            own_disabled_look,
            &theme,
        );

        // The content: icon and label, hidden (not removed) while loading so the size never changes.
        let mut content = div()
            .flex()
            .flex_row()
            .items_center()
            .when(!fill_row || centre_label, |d| d.justify_center())
            .gap(px(4.0))
            .text_color(text_ink)
            .opacity(if state.loading { 0.0 } else { 1.0 });
        if let Some(name) = glyph {
            // `CastleButtonStyle`: the label font is body (13 pt) medium, semibold on the prominent sizes (`Components.swift:96,126-135`).
            content = content.child(icon(name, m.glyph, text_ink).point(13.0).weight(
                if size == ButtonSize::Large {
                    crate::symbols::Weight::Semibold
                } else {
                    crate::symbols::Weight::Medium
                },
            ));
        }
        if let Some(label) = label.filter(|_| !role.is_icon_only()) {
            let style = if matches!(role, ButtonRole::Primary | ButtonRole::DestructiveSolid)
                && size == ButtonSize::Large
            {
                TextStyle::BodySemibold
            } else {
                size.text()
            };
            content = content.child(text_style(div(), style).whitespace_nowrap().child(label));
        }
        if let Some(name) = trailing {
            content = content.child(
                icon(name, m.glyph, text_ink)
                    .point(13.0)
                    .weight(crate::symbols::Weight::Medium),
            );
        }
        let mut root = root.child(content);
        if state.loading {
            root = root.child(loading_mark(
                ElementId::from((id.clone(), "loading")),
                m.glyph,
                text_ink,
            ));
        }

        // Focus: a Tab stop (not while disabled), and the ring while the keyboard navigates.
        let handle = keyed_focus_handle(ElementId::from((id.clone(), "focus")), window, cx);
        if autofocus && !state.is_disabled() {
            // Takes the keyboard once, when it first appears (a sheet's first focus).
            let done =
                window
                    .use_keyed_state(ElementId::from((id.clone(), "autofocus")), cx, |_, _| false);
            if !*done.read(cx) {
                done.update(cx, |d, _| *d = true);
                handle.focus(window, cx);
            }
        }
        let focused =
            !state.is_disabled() && ring_visible(&handle, state.forced.focused, window, cx);
        let ring = focus_ring(
            ElementId::from((id.clone(), "ring")),
            focused,
            radius,
            &theme,
            window,
            cx,
        );
        let mut root = if state.is_disabled() {
            root.cursor(CursorStyle::Arrow)
        } else {
            focus_stop(root, &handle).cursor(CursorStyle::PointingHand)
        };
        if let (Some(handler), false) = (on_click, state.is_disabled()) {
            root = root.on_click(move |e, w, cx| handler(e, w, cx));
        }
        let root = root.child(ring).child(crate::tooltip::anchor());
        match tip {
            Some(tip) => root.tip(tip),
            None => root,
        }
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
    let ring = div()
        .size(px(d))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .border(px((d / 8.0).max(1.5)))
        .border_color(with_alpha(tint, 0.85));
    let core = div().size(px(d * 0.5)).rounded_full();
    let core = if let Some(p) = frozen_phase() {
        core.bg(with_alpha(tint, 0.2 + 0.5 * breath(p)))
            .into_any_element()
    } else if !crate::reduce_motion::continuous_motion_allowed() {
        core.bg(with_alpha(tint, 0.45)).into_any_element()
    } else {
        let period = Duration::from_secs_f32(Timing::WORKING_PULSE);
        core.bg(with_alpha(tint, 0.2))
            .with_animation(
                id,
                Animation::new(period).repeat().with_max_fps(20.0),
                move |c, _| {
                    c.bg(with_alpha(
                        tint,
                        0.2 + 0.5 * breath(phase_now(period.as_secs_f32())),
                    ))
                },
            )
            .into_any_element()
    };
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(ring.child(core))
}

#[cfg(test)]
mod tests {
    use super::*;
    use castle_tokens::Appearance;

    #[test]
    fn heights_follow_the_swift_rules() {
        let h = |r, s| metrics(r, s).height;
        assert_eq!(
            (
                h(ButtonRole::Primary, ButtonSize::Small),
                h(ButtonRole::Primary, ButtonSize::Regular),
                h(ButtonRole::Primary, ButtonSize::Large)
            ),
            (24.0, 30.0, 36.0)
        );
        assert_eq!(
            h(ButtonRole::Toolbar, ButtonSize::Small),
            40.0,
            "the round action is always 40"
        );
        assert_eq!(
            h(ButtonRole::RoundIcon, ButtonSize::Regular),
            30.0,
            "the control circle is 30"
        );
    }

    #[test]
    fn round_buttons_have_a_fixed_side() {
        assert_eq!(
            metrics(ButtonRole::Toolbar, ButtonSize::Regular).side,
            Some(40.0)
        );
        assert_eq!(
            metrics(ButtonRole::RoundIcon, ButtonSize::Regular).side,
            Some(30.0)
        );
        assert_eq!(metrics(ButtonRole::Primary, ButtonSize::Regular).side, None);
    }

    #[test]
    fn only_the_icon_role_has_a_control_radius_and_text_roles_pad_at_the_sides() {
        assert_eq!(
            metrics(ButtonRole::Icon, ButtonSize::Small).radius,
            Some(8.0)
        );
        assert_eq!(
            metrics(ButtonRole::Secondary, ButtonSize::Small).radius,
            None
        );
        assert_eq!(
            metrics(ButtonRole::Secondary, ButtonSize::Small).pad_x,
            12.0
        );
        assert_eq!(
            metrics(ButtonRole::Secondary, ButtonSize::Regular).pad_x,
            16.0
        );
        assert_eq!(metrics(ButtonRole::Primary, ButtonSize::Large).pad_x, 24.0);
        assert_eq!(metrics(ButtonRole::Icon, ButtonSize::Regular).pad_x, 0.0);
        assert_eq!(
            metrics(ButtonRole::Icon, ButtonSize::Regular).min_width,
            Some(30.0)
        );
    }

    #[test]
    fn eight_roles_with_unique_names() {
        let mut names: Vec<_> = ButtonRole::ALL.iter().map(|r| r.name()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 8);
    }

    #[test]
    fn fills_follow_components_swift() {
        let t = Theme::new(Appearance::Light);
        let p = fills(ButtonRole::Primary, false, false, &t);
        assert_eq!(p.rest, t.color(&color::ACCENT_FILL));
        let off = fills(ButtonRole::Primary, false, true, &t);
        assert_eq!(
            off.rest,
            t.color(&color::FILL2),
            "a disabled primary is fill2"
        );
        assert_eq!(
            fills(ButtonRole::Secondary, false, false, &t).rest,
            t.color(&color::FILL)
        );
        assert_eq!(
            fills(ButtonRole::Destructive, false, false, &t).rest,
            t.color(&color::RED_BG)
        );
        assert_eq!(
            fills(ButtonRole::DestructiveSolid, false, false, &t).rest,
            t.color(&color::RED)
        );
        assert_eq!(fills(ButtonRole::Plain, false, false, &t).rest.a, 0.0);
    }

    #[test]
    fn ink_follows_components_swift() {
        let t = Theme::new(Appearance::Dark);
        let i = |r, own| ink(r, false, false, false, false, own, &t);
        assert_eq!(i(ButtonRole::Primary, false), t.color(&color::ACCENT_INK));
        assert_eq!(
            i(ButtonRole::Primary, true),
            t.color(&color::TEXT3),
            "a disabled primary draws text3"
        );
        assert_eq!(i(ButtonRole::Secondary, false), t.color(&color::TEXT));
        assert_eq!(i(ButtonRole::Plain, false), t.color(&color::LINK));
        assert_eq!(i(ButtonRole::Destructive, false), t.color(&color::RED_INK));
        assert_eq!(i(ButtonRole::DestructiveSolid, false), gpui::white());
        assert_eq!(
            ink(ButtonRole::Icon, true, false, false, false, false, &t),
            t.color(&color::TEXT)
        );
        assert_eq!(i(ButtonRole::Icon, false), t.color(&color::TEXT2));
    }

    #[test]
    fn blend_grows_the_alpha_of_a_clear_fill_and_mixes_a_solid_one() {
        let clear = gpui::transparent_black();
        let to = Hsla {
            h: 0.5,
            s: 0.5,
            l: 0.5,
            a: 0.4,
        };
        assert_eq!(blend(clear, to, 0.5).a, 0.2);
        assert_eq!(blend(clear, to, 0.0).a, 0.0);
        let a = gpui::white();
        let b = gpui::black();
        assert!((blend(a, b, 0.5).l - 0.5).abs() < 0.02);
    }
}
