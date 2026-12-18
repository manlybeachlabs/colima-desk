// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! `NSGlassEffectView` through `objc2`: looked up by name at run time, so a Mac older than 26 (no such class) simply has no glass.

use crate::glass::GlassSpec;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2::{class, msg_send, Encode, Encoding, RefEncode};
use objc2_app_kit::{NSAppearance, NSColor, NSView};
use objc2_foundation::MainThreadMarker;
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use std::ffi::c_void;
use std::ptr::NonNull;

fn class() -> Option<&'static AnyClass> {
    AnyClass::get(c"NSGlassEffectView")
}

/// The system glass exists (macOS 26 or later: the class is looked up by name, so 14 and 15 have none and draw flat controls) and the person has not asked for less transparency, which the Swift app answers with
/// its flat palette fill too (`p.glassOpaque`).
pub fn available() -> bool {
    super::macos_major() >= 26
        && class().is_some()
        && MainThreadMarker::new().is_some()
        && !reduce_transparency()
}

fn reduce_transparency() -> bool {
    let workspace = objc2_app_kit::NSWorkspace::sharedWorkspace();
    workspace.accessibilityDisplayShouldReduceTransparency()
        || workspace.accessibilityDisplayShouldIncreaseContrast()
}

pub struct Pane {
    /// The holder GPUI shows: a flat backdrop colour with the glass over it.
    view: Retained<NSView>,
    glass: Retained<NSView>,
}

impl Pane {
    pub fn new(spec: &GlassSpec) -> Option<Self> {
        if !available() {
            return None;
        }
        let class = class()?;
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(40.0, 40.0));
        let margin = f64::from(spec.margin);
        let inner = NSRect::new(
            NSPoint::new(margin, margin),
            NSSize::new(40.0 - 2.0 * margin, 40.0 - 2.0 * margin),
        );
        // SAFETY: NSGlassEffectView is an NSView subclass; `initWithFrame:` is its designated initialiser. The holder is a plain NSView.
        let (view, glass) = unsafe {
            let holder_alloc: *mut AnyObject = msg_send![class!(NSView), alloc];
            let holder_ptr: *mut AnyObject = msg_send![holder_alloc, initWithFrame: frame];
            let glass_alloc: *mut AnyObject = msg_send![class, alloc];
            let glass_ptr: *mut AnyObject = msg_send![glass_alloc, initWithFrame: inner];
            let holder: Option<Retained<NSView>> = Retained::from_raw(holder_ptr.cast());
            let glass: Option<Retained<NSView>> = Retained::from_raw(glass_ptr.cast());
            (holder?, glass?)
        };
        // SAFETY: `glass` becomes a subview of `view`, which keeps it; both stay alive in `Pane`.
        unsafe {
            let _: () = msg_send![&*view, addSubview: &*glass];
            // 2 | 16: width and height follow the holder, so the margin stays.
            let _: () = msg_send![&*glass, setAutoresizingMask: 18usize];
        }
        let pane = Self { view, glass };
        pane.update(spec);
        Some(pane)
    }

    pub fn view_ptr(&self) -> NonNull<c_void> {
        NonNull::from(&*self.view).cast()
    }

    pub fn update(&self, spec: &GlassSpec) {
        let view: &AnyObject = &self.glass;
        let holder: &AnyObject = &self.view;
        let appearance_name = NSString::from_str(if spec.dark {
            "NSAppearanceNameDarkAqua"
        } else {
            "NSAppearanceNameAqua"
        });
        // SAFETY: plain property setters of NSGlassEffectView and NSView, called on the main thread with live objects.
        unsafe {
            let _: () = msg_send![view, setCornerRadius: spec.radius as f64];
            let appearance = NSAppearance::appearanceNamed(&appearance_name);
            let _: () = msg_send![view, setAppearance: appearance.as_deref()];
            // `.interactive()` brightens the glass while it is pressed (visible in the dark; light glass is white already).
            let tint = spec
                .tint
                .or(spec.pressed.then_some(if spec.dark {
                    [1.0, 1.0, 1.0, 0.16]
                } else {
                    [1.0, 1.0, 1.0, 0.0]
                }))
                .map(|[r, g, b, a]| {
                    NSColor::colorWithSRGBRed_green_blue_alpha(
                        r as f64, g as f64, b as f64, a as f64,
                    )
                });
            let _: () = msg_send![view, setTintColor: tint.as_deref()];
            let _: () = msg_send![view, setWantsLayer: Bool::YES];
            // The holder carries the glass and paints the backdrop colour (the glass blurs and tints itself with what is behind it).
            let _: () = msg_send![holder, setAppearance: appearance.as_deref()];
            let _: () = msg_send![holder, setWantsLayer: Bool::YES];
            let layer: *mut AnyObject = msg_send![holder, layer];
            if !layer.is_null() {
                let [r, g, b, a] = spec.backdrop.map(f64::from);
                let color = NSColor::colorWithSRGBRed_green_blue_alpha(r, g, b, a);
                let cg: *mut CGColor = msg_send![&*color, CGColor];
                let _: () = msg_send![layer, setBackgroundColor: cg];
            }
        }
        self.press(spec);
    }

    /// The press response: scale about the centre (an affine transform on the view's layer).
    fn press(&self, spec: &GlassSpec) {
        let view: &AnyObject = &self.glass;
        let scale = if spec.pressed { PRESS_SCALE } else { 1.0 };
        // SAFETY: reads the layer's anchor point and sets its affine transform; the layer exists because the view wants one.
        unsafe {
            let layer: *mut AnyObject = msg_send![view, layer];
            if layer.is_null() {
                return;
            }
            let bounds: NSRect = msg_send![view, bounds];
            let (w, h) = (bounds.size.width, bounds.size.height);
            let anchor: NSPoint = msg_send![layer, anchorPoint];
            let (ax, ay) = (anchor.x * w, anchor.y * h);
            let transform = CGAffineTransform {
                a: scale,
                b: 0.0,
                c: 0.0,
                d: scale,
                tx: (w / 2.0 - ax) * (1.0 - scale),
                ty: (h / 2.0 - ay) * (1.0 - scale),
            };
            let _: () = msg_send![layer, setAffineTransform: transform];
        }
    }
}

/// How much the pane grows while pressed (`.interactive()` swells it a few percent).
const PRESS_SCALE: f64 = 1.06;

/// `CGColorRef`'s pointee, for the type check of `msg_send!`.
#[repr(C)]
struct CGColor {
    _private: [u8; 0],
}

// SAFETY: `CGColorRef` is a pointer to an opaque `CGColor` struct.
unsafe impl RefEncode for CGColor {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("CGColor", &[]));
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CGAffineTransform {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    tx: f64,
    ty: f64,
}

// SAFETY: the layout and encoding of CoreGraphics' `CGAffineTransform` (six CGFloats).
unsafe impl Encode for CGAffineTransform {
    const ENCODING: Encoding = Encoding::Struct(
        "CGAffineTransform",
        &[
            Encoding::Double,
            Encoding::Double,
            Encoding::Double,
            Encoding::Double,
            Encoding::Double,
            Encoding::Double,
        ],
    );
}
