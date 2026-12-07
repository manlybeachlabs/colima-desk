import AppKit
import CastleDesign

/// Draws the status icon: the brand kit's llama (`MenuBarTemplate.png`, owner review 6), four states. A template image, so the system
/// tints it for a light or dark menu bar. (Before: a container with ribs adapted from colima-desktop's `StatusIconRenderer`; its badge stays.)
///
/// | State | Look |
/// |---|---|
/// | running | the llama, whole |
/// | changing | the llama fading in, step by step (`frame`) |
/// | stopped | the llama, faint |
/// | error | the llama with a badge |
public enum StatusIcon {
    public static let frameCount = 5
    /// The kit's template is 18 x 18 pt.
    public static let size = NSSize(width: 18, height: 18)
    /// How strong the llama is drawn when no machine runs (and the faintest frame of a change).
    public static let faint: CGFloat = 0.4

    public static func image(for state: IconState, frame: Int = 0) -> NSImage {
        let image = NSImage(size: size, flipped: false) { rect in
            draw(state, frame: frame, in: rect)
            return true
        }
        image.isTemplate = true
        image.accessibilityDescription = state.accessibilityText
        return image
    }

    /// A transition never starts on the faint llama, so it never looks like "stopped".
    public static func firstFrame(for state: IconState) -> Int { state == .changing ? 1 : 0 }

    /// How strong the llama is drawn in a state (a change steps from faint to whole over its frames).
    public static func strength(_ state: IconState, frame: Int = 0) -> CGFloat {
        switch state {
        case .running, .error: 1
        case .stopped: faint
        case .changing: faint + (1 - faint) * CGFloat(frame % frameCount) / CGFloat(frameCount - 1)
        }
    }

    private static func draw(_ state: IconState, frame: Int, in rect: NSRect) {
        let color = NSColor.black
        if let llama = BrandArt.menuBarTemplate {
            llama.draw(in: rect, from: .zero, operation: .sourceOver, fraction: strength(state, frame: frame))
        } else {
            color.withAlphaComponent(strength(state, frame: frame)).setFill()
            NSBezierPath(roundedRect: rect.insetBy(dx: 2, dy: 3), xRadius: 2, yRadius: 2).fill()
        }
        if state == .error { drawBadge(center: NSPoint(x: 14, y: 4.5), radius: 4, color: color) }
    }

    private static func circle(center: NSPoint, radius: CGFloat) -> NSBezierPath {
        NSBezierPath(ovalIn: NSRect(x: center.x - radius, y: center.y - radius, width: radius * 2, height: radius * 2))
    }

    /// A filled disc with a cut-out exclamation mark and a clear halo (canvas not flipped).
    private static func drawBadge(center: NSPoint, radius: CGFloat, color: NSColor) {
        NSGraphicsContext.current?.compositingOperation = .clear
        circle(center: center, radius: radius + 0.9).fill()
        NSGraphicsContext.current?.compositingOperation = .sourceOver
        color.setFill()
        circle(center: center, radius: radius).fill()
        NSGraphicsContext.current?.compositingOperation = .clear
        let unit = radius / 3.1
        let barTop = center.y + 2.1 * unit
        let barBottom = center.y - 0.5 * unit
        NSBezierPath(roundedRect: NSRect(x: center.x - 0.55 * unit, y: min(barTop, barBottom), width: 1.1 * unit, height: 2.6 * unit), xRadius: 0.55 * unit, yRadius: 0.55 * unit).fill()
        circle(center: NSPoint(x: center.x, y: center.y - 1.6 * unit), radius: 0.6 * unit).fill()
        NSGraphicsContext.current?.compositingOperation = .sourceOver
    }
}
