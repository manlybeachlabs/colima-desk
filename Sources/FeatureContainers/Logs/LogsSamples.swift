import DeskKit
import Foundation

/// Fixed sample lines for snapshots and tests (no clock, no randomness).
public enum LogsSamples {
    public static let epoch = Date(timeIntervalSince1970: 1_780_000_000)

    public static func lines(_ count: Int, name: String = "shop-web-1") -> [LogLine] {
        let messages = ["GET / 200 0.8ms", "GET /health 200 0.2ms", "worker heartbeat", "POST /api/orders 201 12ms", "cache miss for key session:%d", "WARN slow query 210ms"]
        return (0..<count).map { n in
            LogLine(stream: n % 9 == 8 ? .stderr : .stdout, time: epoch.addingTimeInterval(Double(n)),
                    text: "\(name) | " + messages[n % messages.count].replacingOccurrences(of: "%d", with: "\(n)"))
        }
    }

    public static let coloured: [LogLine] = [
        LogLine(time: epoch, text: "\u{1B}[32mOK\u{1B}[0m server started on :8080"),
        LogLine(time: epoch.addingTimeInterval(1), text: "\u{1B}[1;33mWARN\u{1B}[0m disk at 91%"),
        LogLine(stream: .stderr, time: epoch.addingTimeInterval(2), text: "\u{1B}[31mERROR\u{1B}[0m connection refused (db:5432)"),
        LogLine(time: epoch.addingTimeInterval(3), text: "\u{1B}[36mINFO\u{1B}[0m ready"),
    ]

    public static let longLine = LogLine(time: epoch, text: "shop-api-1 | " + String(repeating: "very-long-container-log-message-without-spaces-", count: 8))
}

extension LogsFeature.State {
    /// A state with lines already in, for snapshots and tests.
    public init(machine: String = "default", containerID: String = "shop-web-1", lines: [LogLine], stream: StreamState = .streaming) {
        self.init(machine: machine, containerID: containerID, containerName: containerID)
        append(lines)
        self.stream = stream
    }
}
