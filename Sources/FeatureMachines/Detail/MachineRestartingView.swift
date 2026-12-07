import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The rows of a machine restarting to turn Kubernetes on or off: the real steps (restart, download Kubernetes with its amount, start it),
/// each with its time, Colima's latest line, the bar while Kubernetes downloads (T3). Pure, so tests read it without a view.
public struct RestartProgressFacts: Equatable, Sendable {
    public var title: String
    public var rows: [StepRow]
    public var line: String?
    public var fraction: Double?
    /// "step 2 of 4 · 0:50"
    public var total: String

    public init(_ progress: OperationProgress, now: Date) {
        title = progress.title
        rows = progress.steps.map { step in
            let elapsed = step.started.map { ElapsedText.format((step.finished ?? now).timeIntervalSince($0)) }
            return StepRow(title: progress.words(step), status: StepRow.Status(rawValue: step.status.rawValue) ?? .waiting,
                           elapsed: step.status == .waiting ? nil : elapsed)
        }
        line = progress.lastLine
        fraction = progress.current?.step == .kubernetesDownload ? progress.fraction : nil
        total = progress.footer
    }
}

extension MachinesFeature.State {
    /// The running edit of `name` that turns Kubernetes on or off, as progress; nil otherwise.
    public func kubernetesRestart(_ name: String) -> OperationProgress? {
        guard let op = operations[name], op.kind == .edit, op.purpose != nil, !op.state.isFinished, !op.stepsDone else { return nil }
        return OperationProgress(op, now: max(now ?? op.started, op.started))
    }
}

/// The detail of a machine restarting for Kubernetes: its steps in full, and once whose download it is (owner 2.2).
struct MachineRestartingView: View {
    let name: String
    let progress: OperationProgress
    @Environment(\.palette) private var p

    var body: some View {
        let facts = RestartProgressFacts(progress, now: progress.started.addingTimeInterval(progress.elapsed))
        CastleScroll {
            VStack(alignment: .leading, spacing: CastleSpace.l) {
                Text(facts.title).font(.castle(.title, .semibold)).foregroundStyle(p.text).lineLimit(1).truncationMode(.middle)
                    .accessibilityIdentifier("machines-restarting-title")
                StepProgressView(rows: facts.rows, line: facts.line, fraction: facts.fraction, total: facts.total, idPrefix: "machines-restarting")
                VStack(alignment: .leading, spacing: CastleSpace.xs) {
                    Text("Its containers stop while it restarts and come back when it is running again.")
                    if progress.purpose == .kubernetesOn { Text(KubernetesNotice.whoDownloads) }
                }
                .font(.castle(.caption)).foregroundStyle(p.text2).fixedSize(horizontal: false, vertical: true)
                .accessibilityElement(children: .combine).accessibilityIdentifier("machines-restarting-note")
            }
            .padding(.horizontal, CastleSpace.l).padding(.top, CastleSpace.m).padding(.bottom, CastleSpace.xl)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .accessibilityElement(children: .contain).accessibilityIdentifier("machines-restarting")
    }
}
