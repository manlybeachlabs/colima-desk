import Foundation

/// A memory figure said one way by the Monitor page and `cdesk stats`: binary units written MB and GB, MB below a gigabyte
/// ("39 MB", "99.5 MB", "2.4 GB"), so a small container never reads "0 GB".
public enum MemoryText {
    public static func figure(_ bytes: Int64) -> String {
        let value = Double(max(0, bytes))
        if value < Double(1 << 30) { return number(value / Double(1 << 20)) + " MB" }
        return number(value / Double(1 << 30)) + " GB"
    }

    /// One decimal at most, none when whole, a dot for decimals on every Mac.
    private static func number(_ value: Double) -> String {
        let rounded = (value * 10).rounded() / 10
        return rounded == rounded.rounded() ? String(Int(rounded)) : String(format: "%.1f", locale: Locale(identifier: "en_US"), rounded)
    }
}
