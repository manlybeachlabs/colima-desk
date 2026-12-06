import CastleDesign
import ComposableArchitecture
import DeskKit
import AppKit
import SwiftUI

/// The detail of a machine being created (T4): the same steps and words as the New Machine sheet, the config being created, the time so
/// far, Colima's latest line and Cancel…, from the press until the machine is running; then the normal detail.
struct MachineCreatingView: View {
    let store: StoreOf<MachinesFeature>
    let name: String
    let facts: CreateProgressFacts
    @Environment(\.palette) private var p

    var body: some View {
        let config = store.state.creatingConfig(name)
        let failure = store.createFailures[name]
        CastleScroll {
            VStack(alignment: .leading, spacing: CastleSpace.l) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(failure == nil ? OperationProgress.title(.create, machine: name) : "Couldn't create \(name)").font(.castle(.title, .semibold)).foregroundStyle(p.text).lineLimit(1).truncationMode(.middle)
                        .accessibilityIdentifier("machines-creating-title")
                    Text(MachineRowFacts.facts(config)).font(.castle(.body)).foregroundStyle(p.text2).lineLimit(1)
                        .accessibilityIdentifier("machines-creating-config")
                }
                // A failed create shows no live line ("Colima: Creating and starting the machine…" read as still working, EV2-10): the
                // failed step and Colima's message below say what happened.
                StepProgressView(rows: facts.rows, line: failure == nil ? facts.line : nil, fraction: facts.fraction, total: facts.total, idPrefix: "machines-creating")
                if let failure {
                    // The sheet's words: Colima's message in plain words, what to do next, Try Again (T5).
                    VStack(alignment: .leading, spacing: CastleSpace.xs) {
                        Text(failure.message).font(.castle(.body)).foregroundStyle(p.text).fixedSize(horizontal: false, vertical: true)
                            .textSelection(.enabled).accessibilityIdentifier("machines-creating-error")
                        Text(CreateProgressFacts.whatToDo(facts.failedStep)).font(.castle(.body)).foregroundStyle(p.text2)
                            .fixedSize(horizontal: false, vertical: true).accessibilityIdentifier("machines-creating-what-to-do")
                    }
                    HStack(spacing: CastleSpace.s) {
                        Button("Copy Log") { _ = copy((failure.operation?.progress ?? []).joined(separator: "\n") + "\n" + failure.error.message) }
                            .buttonStyle(.castle(.secondary)).accessibilityIdentifier("machines-creating-copy-log")
                        Spacer()
                        Button("Close") { store.send(.createFailureClosed(name)) }.buttonStyle(.castle(.secondary))
                            .accessibilityIdentifier("machines-creating-close")
                        Button("Try Again") { store.send(.createRetryTapped(name)) }.buttonStyle(.castle(.primary))
                            .accessibilityIdentifier("machines-creating-retry")
                    }
                } else {
                    Text(config.activate ? "The first machine takes 1 to 5 minutes. Progress also shows in the menu bar." : "Progress also shows in the menu bar.")
                        .font(.castle(.caption)).foregroundStyle(p.text2).fixedSize(horizontal: false, vertical: true)
                        .accessibilityIdentifier("machines-creating-note")
                    HStack {
                        Spacer()
                        // Gone (its room kept, so nothing moves) while the done steps stay their moment: the machine exists, nothing to cancel.
                        Button("Cancel…") { store.send(.createCancelTapped(name)) }.buttonStyle(.castle(.secondary))
                            .accessibilityIdentifier("machines-creating-cancel")
                            .opacity(facts.isDone ? 0 : 1).disabled(facts.isDone).accessibilityHidden(facts.isDone)
                    }
                }
            }
            .padding(.horizontal, CastleSpace.l).padding(.bottom, CastleSpace.xl)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .accessibilityElement(children: .contain).accessibilityIdentifier("machines-creating")
    }

    private func copy(_ text: String) -> Bool {
        NSPasteboard.general.clearContents()
        return NSPasteboard.general.setString(text, forType: .string)
    }
}
