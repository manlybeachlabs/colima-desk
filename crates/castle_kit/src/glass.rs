// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Liquid Glass under a round button or a capsule (the Swift app's `.glassEffect(.regular.interactive(), in: Circle())`).
//!
//! The kit does not name a system. The app installs a [`GlassFactory`] at start (the Mac's, from `desk_platform`: a native
//! `NSGlassEffectView`); [`pane`] then gives an element to put *under* the button's own, and the button leaves its flat disc out.
//! Where no factory is installed (Linux, a headless picture, a Mac before 26, Reduce Transparency) [`pane`] gives `None` and the
//! button draws the disc as before.
//!
//! GPUI composites a native view beneath its own content, so the pane draws first and everything the button paints is over it. The
//! view is patched to be passive (`NativeView::set_passive`): it never takes the mouse, so the button above keeps hover, press and click.

use gpui::{
    div, prelude::*, px, AnyElement, App, Context, ElementId, Entity, MouseButton, NativeView,
    Stateful, Window,
};
use std::ffi::c_void;
use std::ptr::NonNull;
use std::rc::Rc;

/// The room the pane takes around its button so the glass can draw its shadow there (the Swift glass has one).
pub const MARGIN: f32 = 6.0;

/// What the pane looks like; GPUI gives the pane its frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassLook {
    /// Room around the button the pane's holder takes for the glass's soft shadow, in points (see [`MARGIN`]).
    pub margin: f32,
    /// Corner radius in points (half the height for a circle or capsule).
    pub radius: f32,
    /// The flat fill behind the pane (sRGB with alpha): the page's or the sidebar's, what the glass blurs and tints itself with.
    pub backdrop: [f32; 4],
    /// The window's appearance, so the glass is drawn light or dark with the page.
    pub dark: bool,
    /// A colour the glass takes (sRGB with alpha): a selected or prominent button.
    pub tint: Option<[f32; 4]>,
    /// The pointer is down on the button: the pane grows a little, as `.interactive()` does.
    pub pressed: bool,
}

/// One live pane, as the platform makes it.
pub trait GlassPane {
    /// The native view (an `NSView` on the Mac), valid while the pane lives.
    fn view_ptr(&self) -> NonNull<c_void>;
    fn update(&self, look: &GlassLook);
}

/// Makes panes. The app installs one with [`install`].
pub trait GlassFactory {
    fn make(&self, look: &GlassLook) -> Option<Box<dyn GlassPane>>;
}

struct Installed(Rc<dyn GlassFactory>);
impl gpui::Global for Installed {}

/// Prototype (b) of the glass write-up: glass drawn by GPUI itself (no native view): a milky fill, a light rim, a specular crescent
/// and a soft shadow, over the flat page. No backdrop blur (GPUI's Metal renderer has no glass pass; the wgpu one is Linux's).
struct DrawnGlass;
impl gpui::Global for DrawnGlass {}

/// Turns the drawn prototype on (instead of the system's glass).
pub fn install_drawn(cx: &mut App) {
    cx.set_global(DrawnGlass);
}

/// Turns glass on for the app (call once at start, on the main thread).
pub fn install(factory: Rc<dyn GlassFactory>, cx: &mut App) {
    cx.set_global(Installed(factory));
}

/// Whether a factory is installed.
pub fn installed(cx: &App) -> bool {
    cx.try_global::<Installed>().is_some() || cx.try_global::<DrawnGlass>().is_some()
}

#[derive(Default)]
struct PaneState {
    native: Option<NativeView>,
    pane: Option<Box<dyn GlassPane>>,
    look: Option<GlassLook>,
    pressed: bool,
    /// A pane was asked for once; if the platform made none, it is not asked again.
    tried: bool,
}

fn state_key(id: &ElementId) -> ElementId {
    ElementId::from((id.clone(), "glass"))
}

/// The pane of `id` (made on first use), or `None` where there is no glass.
fn state(
    id: &ElementId,
    look: &GlassLook,
    window: &mut Window,
    cx: &mut App,
) -> Option<Entity<PaneState>> {
    let factory = cx.try_global::<Installed>()?.0.clone();
    let state = window.use_keyed_state(state_key(id), cx, |_, _: &mut Context<PaneState>| {
        PaneState::default()
    });
    if !state.read(cx).tried {
        let mut made = None;
        if let Some(pane) = factory.make(look) {
            // SAFETY: `view_ptr` is a live NSView with no superview, made for this window's platform; GPUI retains it.
            if let Ok(native) = unsafe { NativeView::new(pane.view_ptr(), window, cx) } {
                native.set_passive(true);
                made = Some((native, pane));
            }
        }
        state.update(cx, |s, _| {
            s.tried = true;
            if let Some((native, pane)) = made {
                s.native = Some(native);
                s.pane = Some(pane);
            }
        });
    }
    state.read(cx).native.is_some().then_some(state)
}

/// The glass to put under the button `id`, absolutely filling it, or `None` where the button keeps its flat disc.
pub fn pane(
    id: &ElementId,
    mut look: GlassLook,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    if cx.try_global::<DrawnGlass>().is_some() {
        return Some(drawn(look));
    }
    let state = state(id, &look, window, cx)?;
    look.pressed = state.read(cx).pressed;
    let (native, changed) = {
        let s = state.read(cx);
        (s.native.clone()?, s.look != Some(look))
    };
    // Behind its native views the window shows this colour (what the glass blurs and tints itself with); the view that paints last decides.
    let [r, g, b, a] = look.backdrop;
    native.set_background(gpui::Rgba { r, g, b, a }, cx);
    if changed {
        state.update(cx, |s, _| {
            if let Some(pane) = &s.pane {
                pane.update(&look);
            }
            s.look = Some(look);
        });
    }
    Some(
        div()
            .absolute()
            .top(px(-look.margin))
            .left(px(-look.margin))
            .right(px(-look.margin))
            .bottom(px(-look.margin))
            .child(native)
            .into_any_element(),
    )
}

/// The drawn pane: three layers (the body with its shadow, the specular crescent on top, the rim).
fn drawn(look: GlassLook) -> AnyElement {
    use gpui::{hsla, linear_color_stop, linear_gradient, point, BoxShadow};
    let (body, top, rim, shadow) = if look.dark {
        (
            hsla(0.0, 0.0, 1.0, 0.13),
            hsla(0.0, 0.0, 1.0, 0.20),
            hsla(0.0, 0.0, 1.0, 0.28),
            0.40,
        )
    } else {
        (
            hsla(0.0, 0.0, 1.0, 0.82),
            hsla(0.0, 0.0, 1.0, 0.95),
            hsla(0.0, 0.0, 0.0, 0.16),
            0.10,
        )
    };
    let shadows = vec![
        BoxShadow {
            color: hsla(0.0, 0.0, 0.0, shadow),
            offset: point(px(0.0), px(2.0)),
            blur_radius: px(8.0),
            spread_radius: px(0.0),
            inset: false,
        },
        BoxShadow {
            color: hsla(0.0, 0.0, 0.0, shadow * 0.6),
            offset: point(px(0.0), px(0.5)),
            blur_radius: px(1.0),
            spread_radius: px(0.0),
            inset: false,
        },
    ];
    div()
        .absolute()
        .inset_0()
        .rounded_full()
        .bg(body)
        .shadow(shadows)
        .border(px(0.5))
        .border_color(rim)
        .child(
            // The specular crescent: a bright band along the top edge that fades out by the middle.
            div()
                .absolute()
                .top(px(1.0))
                .left(px(3.0))
                .right(px(3.0))
                .h(px(look.radius * 0.9))
                .rounded_t_full()
                .bg(linear_gradient(
                    180.0,
                    linear_color_stop(top, 0.0),
                    linear_color_stop(hsla(0.0, 0.0, 1.0, 0.0), 1.0),
                )),
        )
        .into_any_element()
}

/// Follows the pointer's press on `button` so the pane can swell while it is down.
pub fn track_press(
    button: Stateful<gpui::Div>,
    id: &ElementId,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<gpui::Div> {
    let entity = window.use_keyed_state(state_key(id), cx, |_, _: &mut Context<PaneState>| {
        PaneState::default()
    });
    let set = move |entity: &Entity<PaneState>, pressed: bool, cx: &mut App| {
        entity.update(cx, |s, cx| {
            if s.pressed != pressed {
                s.pressed = pressed;
                cx.notify();
            }
        });
    };
    let (down, up, out) = (entity.clone(), entity.clone(), entity);
    button
        .on_mouse_down(MouseButton::Left, move |_, _, cx| set(&down, true, cx))
        .on_mouse_up(MouseButton::Left, move |_, _, cx| set(&up, false, cx))
        .on_mouse_up_out(MouseButton::Left, move |_, _, cx| set(&out, false, cx))
}

/// A theme colour as sRGB with alpha, for [`GlassLook::backdrop`].
pub fn rgba_of(color: gpui::Hsla) -> [f32; 4] {
    let c = color.to_rgb();
    [c.r, c.g, c.b, c.a]
}

/// Whether the pointer is down on the button `id` (its glass is swelling): the label dims then, as the Swift toolbar's does.
pub fn pressed(id: &ElementId, window: &mut Window, cx: &mut App) -> bool {
    let entity = window.use_keyed_state(state_key(id), cx, |_, _: &mut Context<PaneState>| {
        PaneState::default()
    });
    entity.read(cx).pressed
}
