import CryptoKit
import Foundation

enum FakeUtil {
    static func hash(_ seed: String) -> String {
        SHA256.hash(data: Data(seed.utf8)).map { String(format: "%02x", $0) }.joined()
    }

    static let isoFormatter: DateFormatter = {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.timeZone = TimeZone(identifier: "UTC")
        f.dateFormat = "yyyy-MM-dd'T'HH:mm:ss.SSSSSS'000Z'"
        return f
    }()

    static let isoLock = NSLock()

    static func iso(_ date: Date) -> String {
        isoLock.lock(); defer { isoLock.unlock() }
        return isoFormatter.string(from: date)
    }

    static func humanAge(_ seconds: TimeInterval) -> String {
        let s = Int(max(0, seconds))
        if s < 1 { return "Less than a second" }
        if s < 60 { return "\(s) seconds" }
        if s < 120 { return "About a minute" }
        if s < 3600 { return "\(s / 60) minutes" }
        if s < 7200 { return "About an hour" }
        if s < 86400 { return "\(s / 3600) hours" }
        if s < 172800 { return "About a day" }
        return "\(s / 86400) days"
    }
}
