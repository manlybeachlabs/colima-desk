import SwiftUI

/// One row of a step list: its words, its status and its time.
public struct StepRow: Equatable, Hashable, Sendable {
    public enum Status: String, Equatable, Hashable, Sendable, CaseIterable { case waiting, running, done, failed }

    public var title: String
    public var status: Status
    /// "0:42" for a running or finished step; nil for a waiting one.
    public var elapsed: String?

    public init(title: String, status: Status, elapsed: String? = nil) {
        self.title = title
        self.status = status
        self.elapsed = elapsed
    }
}

/// The steps of a long operation (creating or starting a machine) as a list: a mark per step (waiting circle, spinner, check, cross),
/// the current one in semibold, the time of each, an optional bar (the download), Colima's latest line and the total ("step 2 of 4 · 0:50").
/// AX ids: `<idPrefix>-step-<n>` per row (1-based) with the status as its value, a marker `<idPrefix>-step-<n>-<status>`, `<idPrefix>-line`,
/// `<idPrefix>-elapsed`, `<idPrefix>-fraction`.
public struct StepProgressView: View {
    @Environment(\.palette) private var p
    let rows: [StepRow]
    let line: String?
    let fraction: Double?
    let total: String
    let idPrefix: String

    public init(rows: [StepRow], line: String?, fraction: Double?, total: String, idPrefix: String) {
        self.rows = rows
        self.line = line
        self.fraction = fraction
        self.total = total
        self.idPrefix = idPrefix
    }

    /// The height of one step row.
    public static var rowHeight: CGFloat { 28 }

    public var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.s) {
            VStack(alignment: .leading, spacing: 0) {
                ForEach(Array(rows.enumerated()), id: \.offset) { index, row in
                    stepRow(row, number: index + 1)
                }
            }
            if let fraction {
                Meter(fraction).frame(maxWidth: .infinity).accessibilityElement().accessibilityLabel("Progress")
                    .accessibilityValue("\(Int((min(1, max(0, fraction)) * 100).rounded())) percent").accessibilityIdentifier("\(idPrefix)-fraction")
            }
            HStack(alignment: .firstTextBaseline, spacing: CastleSpace.s) {
                Text(line.map { "Colima: \($0)" } ?? " ").font(.system(size: CastleScale.caption, design: .monospaced)).foregroundStyle(p.text2)
                    .lineLimit(1).truncationMode(.tail).frame(maxWidth: .infinity, alignment: .leading)
                    // No live line (a failed create, EV2-10): the blank keeps the layout, under its own id.
                    .accessibilityIdentifier(line == nil ? "\(idPrefix)-line-none" : "\(idPrefix)-line")
                Text(total).font(.castle(.caption).monospacedDigit()).foregroundStyle(p.text2).fixedSize()
                    .accessibilityIdentifier("\(idPrefix)-elapsed")
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("\(idPrefix)-steps")
    }

    private func stepRow(_ row: StepRow, number: Int) -> some View {
        HStack(spacing: CastleSpace.s) {
            StepMark(status: row.status).frame(width: 16, height: 16)
                .accessibilityElement().accessibilityLabel(row.status.rawValue).accessibilityIdentifier("\(idPrefix)-step-\(number)-\(row.status.rawValue)")
            Text(row.title).font(.castle(.body, row.status == .running ? .semibold : .regular))
                .foregroundStyle(row.status == .waiting ? p.text3 : row.status == .failed ? p.redInk : p.text)
                .lineLimit(1).truncationMode(.tail)
            Spacer(minLength: CastleSpace.s)
            if let elapsed = row.elapsed {
                Text(elapsed).font(.castle(.caption).monospacedDigit()).foregroundStyle(p.text2)
            }
        }
        .frame(height: Self.rowHeight)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(row.title)
        .accessibilityValue(row.status.rawValue)
        .accessibilityIdentifier("\(idPrefix)-step-\(number)")
    }
}

/// The mark of a step: an empty circle, a spinner, a green check or a red cross.
struct StepMark: View {
    @Environment(\.palette) private var p
    @Environment(\.isStaticRender) private var isStatic
    let status: StepRow.Status
    var body: some View {
        switch status {
        case .waiting:
            Circle().strokeBorder(p.text3, lineWidth: 1.5)
        case .running:
            if isStatic {
                Circle().trim(from: 0, to: 0.7).stroke(p.accent, style: StrokeStyle(lineWidth: 2, lineCap: .round)).rotationEffect(.degrees(-90)).padding(1)
            } else {
                ProgressView().controlSize(.small).scaleEffect(0.8)
            }
        case .done:
            Image(systemName: "checkmark.circle.fill").font(.system(size: 15)).foregroundStyle(p.green)
        case .failed:
            Image(systemName: "xmark.circle.fill").font(.system(size: 15)).foregroundStyle(p.red)
        }
    }
}

/// The compact form for a row or a page: a small spinner, the step words and the time ("Starting Docker… 0:42").
/// AX id `<id>` with the whole line as its value.
public struct StepProgressLine: View {
    @Environment(\.palette) private var p
    let text: String
    let elapsed: String?
    let id: String
    public init(text: String, elapsed: String?, id: String = "step-line") { self.text = text; self.elapsed = elapsed; self.id = id }
    public var body: some View {
        HStack(spacing: CastleSpace.xs) {
            StepMark(status: .running).frame(width: 12, height: 12)
            Text(text).font(.castle(.body)).foregroundStyle(p.text2).lineLimit(1)
            if let elapsed { Text(elapsed).font(.castle(.body).monospacedDigit()).foregroundStyle(p.text2) }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel([text, elapsed].compactMap { $0 }.joined(separator: " "))
        .accessibilityIdentifier(id)
    }
}

/// The step line whose time ticks each second between the updates it is given (EV2-10: the engine-starting time moved in jumps, 0:00 -> 0:03,
/// because the state is read only when an operation changes). Each new `elapsed` restarts the count from that value; an offscreen render
/// shows the value as given.
public struct TickingStepLine: View {
    let text: String
    let elapsed: String?
    let id: String
    @State private var received = Date()
    @Environment(\.isStaticRender) private var isStatic

    public init(text: String, elapsed: String?, id: String = "step-line") { self.text = text; self.elapsed = elapsed; self.id = id }

    public var body: some View {
        if isStatic || Self.seconds(elapsed) == nil {
            StepProgressLine(text: text, elapsed: elapsed, id: id)
        } else {
            TimelineView(.periodic(from: received, by: 1)) { context in
                StepProgressLine(text: text, elapsed: Self.ticked(elapsed, since: received, now: context.date), id: id)
            }
            .onChange(of: elapsed) { received = Date() }
        }
    }

    /// "0:12" read as seconds ("1:02:03" too); nil for anything else.
    public static func seconds(_ text: String?) -> Int? {
        guard let parts = text?.split(separator: ":").map({ Int($0) }), (2...3).contains(parts.count), !parts.contains(nil) else { return nil }
        return parts.compactMap { $0 }.reduce(0) { $0 * 60 + $1 }
    }

    /// The given time plus the whole seconds since it came, in the same form ("0:12" two seconds later is "0:14").
    public static func ticked(_ text: String?, since received: Date, now: Date) -> String? {
        guard let base = seconds(text) else { return text }
        let total = base + max(0, Int(now.timeIntervalSince(received).rounded(.down)))
        let h = total / 3600, m = (total % 3600) / 60, s = total % 60
        return h > 0 ? String(format: "%d:%02d:%02d", h, m, s) : String(format: "%d:%02d", m, s)
    }
}
