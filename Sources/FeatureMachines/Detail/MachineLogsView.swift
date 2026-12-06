import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The Logs tab: Colima's, Lima's and the boot console's log files of the machine, read only, following the end (parity M2).
struct MachineLogsView: View {
    let store: StoreOf<MachineDetailFeature>
    @Environment(\.palette) private var p

    var body: some View {
        VStack(alignment: .leading, spacing: CastleSpace.s) {
            if !store.logs.isEmpty {
                let titles = store.logs.map(\.title)
                CastleTabBar(titles.map { .init($0, id: "machines-logs-file-\($0.lowercased().replacingOccurrences(of: " ", with: "-"))") },
                             selection: titles.firstIndex(of: store.shownLog?.title ?? "") ?? 0) { store.send(.chooseLog(titles[$0])) }
            }
            if let error = store.logsError {
                NoticeBox(tint: .orange) { Text(Sentences.ended(error.message)).font(.castle(.body)).accessibilityIdentifier("machines-logs-error") }
            }
            if let log = store.shownLog {
                Text(log.path).font(.castle(.caption)).foregroundStyle(p.text2).lineLimit(1).truncationMode(.head).textSelection(.enabled)
                    .accessibilityIdentifier("machines-logs-path")
                if log.lines.isEmpty {
                    Text(log.exists ? "\(log.title) has written nothing yet." : "No \(log.title.lowercased()) log yet. It appears once the machine has started.")
                        .font(.castle(.body)).foregroundStyle(p.text2).padding(.vertical, CastleSpace.m)
                        .accessibilityIdentifier("machines-logs-empty")
                } else {
                    Text(log.lines.joined(separator: "\n"))
                        .font(.system(size: CastleScale.caption, design: .monospaced)).foregroundStyle(p.text)
                        .textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(CastleSpace.s)
                        .background(p.fill, in: RoundedRectangle(cornerRadius: 6))
                        .accessibilityIdentifier("machines-logs-text")
                }
            } else if store.logsError == nil {
                Text("Reading the logs…").font(.castle(.body)).foregroundStyle(p.text2).accessibilityIdentifier("machines-logs-loading")
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .contain).accessibilityIdentifier("machines-logs")
    }
}
