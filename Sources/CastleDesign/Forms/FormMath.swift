import Foundation

/// The small rules behind the form rows, as pure functions so tests need no view.
public enum FormMath {
    /// `value` moved by `steps` of `step`, kept inside `range`.
    public static func stepped(_ value: Int, by steps: Int, step: Int = 1, in range: ClosedRange<Int>) -> Int {
        min(max(value + steps * step, range.lowerBound), range.upperBound)
    }
    /// `value` snapped to the nearest step from the range's start and kept inside it.
    public static func snapped(_ value: Double, step: Double, in range: ClosedRange<Double>) -> Double {
        guard step > 0 else { return min(max(value, range.lowerBound), range.upperBound) }
        let n = ((value - range.lowerBound) / step).rounded()
        return min(max(range.lowerBound + n * step, range.lowerBound), range.upperBound)
    }
    /// 0 to 1 position of `value` in `range`.
    public static func fraction(_ value: Double, in range: ClosedRange<Double>) -> Double {
        let span = range.upperBound - range.lowerBound
        return span > 0 ? min(max((value - range.lowerBound) / span, 0), 1) : 0
    }
    /// A path with its middle cut when longer than `limit`: the end (the folder's own name) stays.
    public static func shortened(path: String, limit: Int = 44) -> String {
        guard path.count > limit, limit > 8 else { return path }
        let tail = path.suffix(limit * 2 / 3), head = path.prefix(limit - tail.count - 1)
        return "\(head)…\(tail)"
    }
}
