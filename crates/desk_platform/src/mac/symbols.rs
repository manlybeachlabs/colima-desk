// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! SF Symbols through AppKit with `objc2`: `NSImage(systemSymbolName:)` with an `NSImageSymbolConfiguration`, drawn into an
//! `NSBitmapImageRep` of the window's pixel scale. Nothing of the symbols is stored (their licence forbids it): each is asked of macOS.
//! Monochrome symbols are drawn as a template and tinted with the source-in operation (a knocked-out check stays knocked out, as in
//! SwiftUI's `.monochrome`); hierarchical and palette ones carry their colours in the configuration.

use crate::symbols::{Bitmap, Draw, Paint};
use objc2::rc::{autoreleasepool, Allocated, Retained};
use objc2::runtime::{AnyObject, Bool};
use objc2::{class, msg_send};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

#[link(name = "AppKit", kind = "framework")]
extern "C" {
    fn NSRectFillUsingOperation(rect: NSRect, op: usize);
}

/// `NSCompositingOperationSourceOver` and `…SourceIn`.
const SOURCE_OVER: usize = 2;
const SOURCE_IN: usize = 5;

fn symbol(name: &str) -> Option<Retained<AnyObject>> {
    let name = NSString::from_str(name);
    // SAFETY: a class method that takes an NSString and a nullable description; it returns an autoreleased NSImage or nil.
    unsafe {
        msg_send![class!(NSImage), imageWithSystemSymbolName: &*name, accessibilityDescription: None::<&NSString>]
    }
}

pub fn exists(name: &str) -> bool {
    autoreleasepool(|_| symbol(name).is_some())
}

fn color(c: [f32; 4]) -> Retained<AnyObject> {
    // SAFETY: `colorWithDeviceRed:green:blue:alpha:` is a class method returning an autoreleased NSColor. Device RGB keeps the numbers
    // as they are, as GPUI's colours are not converted either.
    unsafe {
        msg_send![class!(NSColor), colorWithDeviceRed: f64::from(c[0]), green: f64::from(c[1]), blue: f64::from(c[2]), alpha: f64::from(c[3])]
    }
}

pub fn draw(d: &Draw) -> Option<Bitmap> {
    let side = (d.box_size * d.pixel_scale).round().max(1.0) as isize;
    autoreleasepool(|_| draw_in_pool(d, side))
}

fn draw_in_pool(d: &Draw, side: isize) -> Option<Bitmap> {
    let base = symbol(d.name)?;
    // SAFETY: every message below goes to an object of the class that answers it (NSImage, NSImageSymbolConfiguration, NSBitmapImageRep,
    // NSGraphicsContext, NSColor), with the argument types AppKit declares; the bitmap's memory is read only while `rep` is alive.
    unsafe {
        let config: Retained<AnyObject> = msg_send![
            class!(NSImageSymbolConfiguration),
            configurationWithPointSize: f64::from(d.point), weight: d.weight, scale: isize::from(d.scale)
        ];
        let (config, template_color) = match d.paint {
            Paint::Monochrome(c) => (config, Some(c)),
            Paint::Hierarchical(c) => {
                let colored: Retained<AnyObject> = msg_send![
                    class!(NSImageSymbolConfiguration), configurationWithHierarchicalColor: &*color(c)
                ];
                (
                    msg_send![&*config, configurationByApplyingConfiguration: &*colored],
                    None,
                )
            }
            Paint::Palette(a, b) => {
                let colors: Retained<AnyObject> = msg_send![class!(NSArray), arrayWithObjects: [&*color(a), &*color(b)].as_ptr(), count: 2usize];
                let colored: Retained<AnyObject> = msg_send![
                    class!(NSImageSymbolConfiguration), configurationWithPaletteColors: &*colors
                ];
                (
                    msg_send![&*config, configurationByApplyingConfiguration: &*colored],
                    None,
                )
            }
        };
        let image: Option<Retained<AnyObject>> =
            msg_send![&*base, imageWithSymbolConfiguration: &*config];
        let image = image?;
        let size: NSSize = msg_send![&*image, size];
        let align: NSRect = msg_send![&*image, alignmentRect];

        let space = NSString::from_str("NSDeviceRGBColorSpace");
        let alloc: Allocated<AnyObject> = msg_send![class!(NSBitmapImageRep), alloc];
        let rep: Option<Retained<AnyObject>> = msg_send![
            alloc,
            initWithBitmapDataPlanes: std::ptr::null_mut::<*mut u8>(),
            pixelsWide: side, pixelsHigh: side, bitsPerSample: 8isize, samplesPerPixel: 4isize,
            hasAlpha: Bool::YES, isPlanar: Bool::NO, colorSpaceName: &*space, bytesPerRow: 0isize, bitsPerPixel: 32isize
        ];
        let rep = rep?;
        // The rep's size in points makes the context draw in points whatever the pixel scale.
        let box_size = f64::from(d.box_size);
        let _: () = msg_send![&*rep, setSize: NSSize::new(box_size, box_size)];
        let data: *mut u8 = msg_send![&*rep, bitmapData];
        let stride: isize = msg_send![&*rep, bytesPerRow];
        if data.is_null() || stride <= 0 {
            return None;
        }
        std::ptr::write_bytes(data, 0, (stride * side) as usize);

        let ctx: Option<Retained<AnyObject>> =
            msg_send![class!(NSGraphicsContext), graphicsContextWithBitmapImageRep: &*rep];
        let ctx = ctx?;
        let _: () = msg_send![class!(NSGraphicsContext), saveGraphicsState];
        let _: () = msg_send![class!(NSGraphicsContext), setCurrentContext: &*ctx];
        let _: () = msg_send![&*ctx, setImageInterpolation: 3usize]; // NSImageInterpolationHigh

        // The symbol's alignment rectangle sits at the box's centre: a symbol is laid out on the text line (baseline and cap height),
        // and that is the part to centre, not the glyph's ink.
        if d.rotation != 0.0 {
            let _: () = msg_send![class!(NSGraphicsContext), saveGraphicsState];
            // About the box's centre; AppKit's y axis points up, so clockwise is negative.
            let turn: Retained<AnyObject> = msg_send![class!(NSAffineTransform), transform];
            let _: () = msg_send![&*turn, translateXBy: box_size / 2.0, yBy: box_size / 2.0];
            let _: () = msg_send![&*turn, rotateByDegrees: -f64::from(d.rotation)];
            let _: () = msg_send![&*turn, translateXBy: -box_size / 2.0, yBy: -box_size / 2.0];
            let _: () = msg_send![&*turn, concat];
        }
        let dest = NSRect::new(
            NSPoint::new(
                box_size / 2.0 - (align.origin.x + align.size.width / 2.0),
                box_size / 2.0 - (align.origin.y + align.size.height / 2.0),
            ),
            size,
        );
        let _: () = msg_send![
            &*image, drawInRect: dest, fromRect: NSRect::ZERO, operation: SOURCE_OVER, fraction: 1.0f64
        ];
        if d.rotation != 0.0 {
            let _: () = msg_send![class!(NSGraphicsContext), restoreGraphicsState];
        }
        if let Some(c) = template_color {
            let fill = color(c);
            let _: () = msg_send![&*fill, set];
            NSRectFillUsingOperation(
                NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(box_size, box_size)),
                SOURCE_IN,
            );
        }
        let _: () = msg_send![&*ctx, flushGraphics];
        let _: () = msg_send![class!(NSGraphicsContext), restoreGraphicsState];

        // Rows from the top, premultiplied RGBA to premultiplied BGRA.
        let width = side as usize;
        let mut bgra = Vec::with_capacity(width * width * 4);
        for row in 0..width {
            let line = std::slice::from_raw_parts(data.offset(row as isize * stride), width * 4);
            for px in line.as_chunks::<4>().0 {
                bgra.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
            }
        }
        Some(Bitmap {
            width: width as u32,
            height: width as u32,
            bgra,
        })
    }
}
