import AppKit

/// Draws the status icon: a container with ribs, four states. Adapted from colima-desktop's `StatusIconRenderer` (MIT, Miro Hudak), container style only.
/// A template image, so the system tints it for the menu bar.
///
/// | State | Look |
/// |---|---|
/// | running | filled, ribs cut out |
/// | changing | outline, ribs fill up one by one (`frame`) |
/// | stopped | outline |
/// | error | outline with a badge |
public enum StatusIcon {
    public static let ribCount = 4
    public static let frameCount = ribCount + 1

    public static func image(for state: IconState, frame: Int = 0) -> NSImage {
        let image = NSImage(size: NSSize(width: 20, height: 16), flipped: false) { _ in
            draw(state, frame: frame)
            return true
        }
        image.isTemplate = true
        image.accessibilityDescription = state.accessibilityText
        return image
    }

    /// A transition never starts on an empty box, so it never looks like "stopped".
    public static func firstFrame(for state: IconState) -> Int { state == .changing ? 1 : 0 }

    private static func draw(_ state: IconState, frame: Int) {
        let color = NSColor.black
        let body = NSRect(x: 1.5, y: 2.5, width: 17, height: 11)
        let outline = NSBezierPath(roundedRect: body, xRadius: 2, yRadius: 2)
        outline.lineWidth = 1.5
        color.set()
        switch state {
        case .running:
            outline.fill()
            NSGraphicsContext.current?.compositingOperation = .clear
            ribs(in: body, width: 1.2).forEach { $0.fill() }
            NSGraphicsContext.current?.compositingOperation = .sourceOver
        case .stopped:
            outline.stroke()
            ribs(in: body, width: 1).forEach { $0.fill() }
        case .changing:
            outline.stroke()
            let filled = frame % frameCount
            for (index, rib) in ribs(in: body, width: 1).enumerated() where index >= filled { rib.fill() }
            for rib in ribs(in: body, width: 2).prefix(filled) { rib.fill() }
        case .error:
            outline.stroke()
            ribs(in: body, width: 1).forEach { $0.fill() }
            drawBadge(center: NSPoint(x: 15.5, y: 4.5), radius: 4.5, color: color)
        }
    }

    private static func ribs(in body: NSRect, width: CGFloat) -> [NSBezierPath] {
        let spacing = body.width / CGFloat(ribCount + 1)
        return (1...ribCount).map { index in
            let x = body.minX + spacing * CGFloat(index) - width / 2
            return NSBezierPath(rect: NSRect(x: x, y: body.minY + 2.5, width: width, height: body.height - 5))
        }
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
