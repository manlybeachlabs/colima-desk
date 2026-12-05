import Foundation

/// What the person can change about a terminal: text size and how far back the screen remembers.
public struct TerminalSettings: Equatable, Sendable {
    public static let defaultFontSize = 13
    public static let fontSizes = 9 ... 32
    public static let defaultScrollback = 10_000
    public static let scrollbackLimits = 500 ... 100_000

    public var fontSize: Int
    public var scrollback: Int

    public init(fontSize: Int = defaultFontSize, scrollback: Int = defaultScrollback) {
        self.fontSize = Self.fontSizes.clamped(fontSize)
        self.scrollback = Self.scrollbackLimits.clamped(scrollback)
    }

    public var canGrow: Bool { fontSize < Self.fontSizes.upperBound }
    public var canShrink: Bool { fontSize > Self.fontSizes.lowerBound }

    public mutating func bigger() { fontSize = Self.fontSizes.clamped(fontSize + 1) }
    public mutating func smaller() { fontSize = Self.fontSizes.clamped(fontSize - 1) }
    public mutating func resetFont() { fontSize = Self.defaultFontSize }
}

extension ClosedRange where Bound == Int {
    func clamped(_ value: Int) -> Int { Swift.min(Swift.max(value, lowerBound), upperBound) }
}
