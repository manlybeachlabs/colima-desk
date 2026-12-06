import Foundation

/// A size the way a person reads it, said by one formatter for the whole app. Disk and file sizes count 10^9 bytes to the GB, as Finder does; memory counts 2^30 bytes, as Activity Monitor does.
/// Numbers are written with a dot for decimals on every Mac (`outputLocale`); every function still takes a locale so a test can read the shape of a figure in other regions.
public enum PlainSize {
    /// The number format of every figure the app writes: `en_US`, a dot for decimals, on every Mac and in every program. A script reads the app's output whatever region the Mac is set to ("39.9 GB", never "39,9 GB"), and the app says the same figure the same way, so one number never reads two ways. A test of the format of another region
    /// passes its locale (`de_DE`, `vi_VN`); nothing reads the Mac's region.
    public static let outputLocale = Locale(identifier: "en_US")

    /// The one number: `fractionDigits` at most, no trailing zeros, no thousands separator ("1024" not "1,024": a size is read as one run of digits), the locale's decimal sign.
    public static func number(_ value: Double, fractionDigits: Int, locale: Locale = outputLocale) -> String {
        let formatter = NumberFormatter()
        formatter.locale = locale
        formatter.numberStyle = .decimal
        formatter.usesGroupingSeparator = false
        formatter.minimumFractionDigits = 0
        formatter.maximumFractionDigits = fractionDigits
        formatter.roundingMode = .halfUp
        return formatter.string(from: NSNumber(value: value)) ?? String(value)
    }

    /// Memory: GiB written "GB", one decimal and none when whole ("0.5 GB", "2.1 GB", "6 GB").
    public static func memory(_ bytes: Int64, locale: Locale = outputLocale) -> String {
        "\(number(Double(max(0, bytes)) / Double(1 << 30), fractionDigits: 1, locale: locale)) GB"
    }

    /// Memory in use (a process, a machine's memory now, a chart's axis), the way Activity Monitor and ByteCountFormatter's memory style say it:
    /// whole MB under 1 GB ("0 MB", "48 MB", "512 MB"), GB with one decimal from 1 GB ("1 GB", "1.5 GB"); binary units, like `memory`.
    /// A small use never reads "0 GB".
    public static func memoryInUse(_ bytes: Int64, locale: Locale = outputLocale) -> String {
        let bytes = max(0, bytes)
        if bytes < 1 << 30 { return "\(number((Double(bytes) / Double(1 << 20)).rounded(), fractionDigits: 0, locale: locale)) MB" }
        return memory(bytes, locale: locale)
    }

    /// Memory from mebibytes, the unit a setting is kept in ("4 GB", "0.5 GB").
    public static func memory(mebibytes: Int, locale: Locale = outputLocale) -> String { memory(Int64(max(0, mebibytes)) << 20, locale: locale) }

    /// A disk size, **the one way a size on the disk is said everywhere** : 10^9 bytes to the GB with one decimal and none when whole ("0.2 GB", "64 GB"), and the exact unit below 100 MB
    /// ("12.3 MB", "500 KB", "0 KB"), so a small size never reads "0.0 GB". Free space, the disk's total, what a machine or the app holds, a snapshot, a download: all say it through this. **Free space is the
    /// figure Finder calls available**, which counts the space macOS gives back when it is asked for (purgeable files and local snapshots); the service reads it once (`HostDiskReading`).
    public static func disk(_ bytes: Int64, locale: Locale = outputLocale) -> String {
        if bytes < 100_000_000 { return text(bytes, locale: locale) }
        return "\(number(Double(bytes) / 1_000_000_000, fractionDigits: 1, locale: locale)) GB"
    }

    /// The part of a download or a copy that is done, in whole megabytes ("412 MB", "14,312 MB" in the Mac's number format), for the amounts "412 MB of 4.2 GB": one decimal of a gigabyte moves only
    /// every 100 MB, more than a minute and a half at 1 MB/s, and the page looked stuck.
    public static func megabytes(_ bytes: Int64, locale: Locale = outputLocale) -> String {
        "\(number(Double(max(0, bytes)) / 1_000_000, fractionDigits: 0, locale: locale)) MB"
    }

    /// Disk and files, the way Finder prints them: 10^9 bytes to the GB with one decimal, with MB and KB below it, and TB above (`19.8 GB`, `1.5 MB`, `500 KB`, `0 KB`); the same shape as `disk` .
    public static func text(_ bytes: Int64, locale: Locale = outputLocale) -> String {
        if bytes <= 0 { return "0 KB" }
        let value = Double(bytes)
        switch value {
        case ..<1_000_000: return "\(number(value / 1_000, fractionDigits: 0, locale: locale)) KB"
        case ..<1_000_000_000: return "\(number(value / 1_000_000, fractionDigits: 1, locale: locale)) MB"
        case ..<1_000_000_000_000: return "\(number(value / 1_000_000_000, fractionDigits: 1, locale: locale)) GB"
        default: return "\(number(value / 1_000_000_000_000, fractionDigits: 2, locale: locale)) TB"
        }
    }

    /// A speed: "33 MB/s", "800 KB/s", a whole number and one unit, 10^6 bytes to the MB as sizes are 10^9 to the GB.
    public static func speed(_ bytesPerSecond: Double, locale: Locale = outputLocale) -> String {
        let megabytes = bytesPerSecond / 1_000_000
        if megabytes >= 1 { return "\(number(megabytes.rounded(), fractionDigits: 0, locale: locale)) MB/s" }
        return "\(number(max(1, (megabytes * 1000).rounded()), fractionDigits: 0, locale: locale)) KB/s"
    }

    /// Whole GB of 10^9 bytes ("58 GB"), for a legend that adds up in whole numbers.
    public static func wholeDisk(_ gigabytes: Int, locale: Locale = outputLocale) -> String { "\(number(Double(gigabytes), fractionDigits: 0, locale: locale)) GB" }

    /// The number a figure of `number` says, read back in the same format ("4.5" in en_US, "4,5" in de_DE): the one way a figure is read from its words.
    public static func value(of text: String, locale: Locale = outputLocale) -> Double? {
        let formatter = NumberFormatter()
        formatter.locale = locale
        formatter.numberStyle = .decimal
        return formatter.number(from: text.trimmingCharacters(in: .whitespaces))?.doubleValue
    }

    /// A count with a comma between thousands ("1,240"): files in a folder, containers. The same number format as every size (`outputLocale`), so "1,240 files, 8.5 GB" never reads two ways.
    public static func count(_ value: Int, locale: Locale = outputLocale) -> String {
        let formatter = NumberFormatter()
        formatter.locale = locale
        formatter.numberStyle = .decimal
        formatter.usesGroupingSeparator = true
        return formatter.string(from: NSNumber(value: value)) ?? String(value)
    }

    /// A decimal number with one digit after the point and none when whole, in the one format (`outputLocale`), for a figure beside its own unit ("2.1" of "2.1 of 4 GB").
    public static func plain(_ value: Double, locale: Locale = outputLocale) -> String { number(value, fractionDigits: 1, locale: locale) }
}
