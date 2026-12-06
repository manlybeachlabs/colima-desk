import CastleDesign
import DeskKit
import Foundation

/// The create's progress as words and rows, built from the operation (words §5). Pure, so tests read it without a view.
public struct CreateProgressFacts: Equatable, Sendable {
    public var rows: [StepRow]
    /// Colima's latest line (the view says "Colima: …")
    public var line: String?
    public var fraction: Double?
    /// "step 2 of 4 · 0:50"
    public var total: String
    public var failedStep: MachineStep?
    /// Every step is done: Colima finished and the steps stay a moment (0.6 s) before the running machine shows; nothing left to cancel.
    public var isDone: Bool { !rows.isEmpty && rows.allSatisfy { $0.status == .done } }

    public init(operation: DeskOperation?, config: MachineConfig, firstMachine: Bool, now: Date, started: Date) {
        var op = operation ?? DeskOperation(kind: .create, machine: config.name, state: .running, started: started)
        if op.steps.isEmpty { op.steps = .plan(.create, kubernetes: config.kubernetes, activate: config.activate) }
        let progress = OperationProgress(op, now: now)
        failedStep = progress.failedStep
        let downloading = progress.current?.step == .download
        fraction = downloading && !op.unpacking ? progress.fraction : nil
        rows = progress.steps.map { step in
            let title: String
            switch step.status {
            case .waiting: title = step.step.title
            case .running:
                if step.step == .download, op.unpacking {
                    title = "Unpacking the Linux image…"
                } else if step.step == .download, let bytes = op.downloadedBytes {
                    // Measured from the file growing in Colima's cache: "Downloading the Linux image · 120 of about 330 MB".
                    title = DownloadAmount.sentence(bytes)
                } else if step.step == .download, downloading, let fraction = progress.fraction {
                    title = "\(step.step.runningTitle) \(Int((fraction * 100).rounded()))%"
                } else {
                    title = step.step.runningTitle
                }
            case .done: title = step.step.doneTitle(machine: config.name)
            case .failed: title = step.step.title
            }
            let elapsed: String? = step.started.map { start in ElapsedText.format((step.finished ?? now).timeIntervalSince(start)) }
            return StepRow(title: title, status: StepRow.Status(rawValue: step.status.rawValue) ?? .waiting, elapsed: step.status == .waiting ? nil : elapsed)
        }
        line = progress.lastLine
        total = progress.footer
    }

    /// What to do after a failed step.
    public static func whatToDo(_ step: MachineStep?) -> String {
        switch step {
        case .download: "Check your internet connection and try again."
        case .vm: "Check free disk space and try again."
        default: "Open the log for details."
        }
    }
}

extension MachineSheetFeature.State {
    /// The progress facts of the create shown in the sheet.
    public var createFacts: CreateProgressFacts {
        CreateProgressFacts(operation: operation, config: config, firstMachine: isFirstMachine, now: now ?? createStarted ?? Date(timeIntervalSince1970: 0),
                            started: createStarted ?? now ?? Date(timeIntervalSince1970: 0))
    }

    /// The note under the progress: Hide keeps the create going.
    public var hideNote: String {
        isFirstMachine || config.activate
            ? "The first machine takes 1 to 5 minutes. You can hide this; progress stays in Machines and the menu bar."
            : "You can hide this; progress stays in Machines and the menu bar."
    }

    /// The help of the docker commands toggle (D-037).
    public var activateHelp: String {
        isFirstMachine ? "On for your first machine." : "Off: Terminal keeps using \(dockerTarget ?? "its current Docker")."
    }
}

/// Plain words for Colima's values (ux-r1-create-15).
public enum MachineWords {
    public static func runtime(_ value: ContainerRuntime) -> String {
        switch value {
        case .docker: "Docker"
        case .containerd: "containerd"
        default: value.rawValue
        }
    }

    public static func vmType(_ value: VMType) -> String {
        EngineWords.name(value)
    }

    public static func mountType(_ value: MountType) -> String {
        switch value {
        case .virtiofs: "VirtioFS"
        case .sshfs: "SSHFS"
        default: value.rawValue
        }
    }
}
