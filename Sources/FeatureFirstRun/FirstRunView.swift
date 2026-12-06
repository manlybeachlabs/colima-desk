import AppKit
import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// First run: Colima missing → the install command and Check Again; otherwise a short checklist (Colima, a machine, Docker) with one button on the step that is open.
public struct FirstRunView: View {
    @Environment(\.palette) private var p
    let store: StoreOf<FirstRunFeature>

    public init(store: StoreOf<FirstRunFeature>) {
        self.store = store
    }

    public var body: some View {
        Group {
            switch store.load {
            case .loading:
                VStack(spacing: CastleSpace.m) {
                    IndeterminateMeter().frame(width: 160)
                    Text("Looking at this Mac…").font(.castle(.body)).foregroundStyle(p.text2)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .accessibilityIdentifier("first-run-loading")
            case let .failed(error):
                ErrorScreen(title: "Colima Desk could not look at this Mac", sentence: error.message, details: error.recovery, id: "first-run-error") { store.send(.checkAgain) }
            case .loaded:
                if !store.state.isDone(.colima) {
                    NotInstalledScreen(id: "first-run-colima") { store.send(.checkAgain) }
                } else {
                    checklist
                }
            }
        }
        .background(p.page)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("page-first-run")
        .onAppear { store.send(.onAppear) }
        .toast(store.toast)
    }

    private var checklist: some View {
        VStack(spacing: CastleSpace.l) {
            VStack(spacing: CastleSpace.xs) {
                Text("Welcome to Colima Desk").font(.castle(.largeTitle, .semibold)).foregroundStyle(p.text).accessibilityAddTraits(.isHeader)
                // What a Colima machine is, against Docker Desktop and OrbStack (T1).
                Text("Colima runs Docker inside a small Linux machine on your Mac. Unlike Docker Desktop and OrbStack, you can see the machine, and docker works only while it runs.")
                    .font(.castle(.body)).foregroundStyle(p.text2).multilineTextAlignment(.center).fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: 520)
                    .accessibilityIdentifier("first-run-lead")
            }
            RowsCard {
                stepRow(.colima, title: "Colima is installed", done: store.colimaPath ?? store.settings.colimaPath ?? "", divider: false)
                machineRow
                stepRow(.docker, title: "docker commands in Terminal", done: store.state.dockerLine, todo: store.state.dockerLine,
                        button: "Use Colima", action: .switchToColima, id: "first-run-switch")
            }
            .frame(maxWidth: 520)
            Button(store.currentStep == nil ? "Get Started" : "Skip for Now") { store.send(.finish) }
                .buttonStyle(.castle(store.currentStep == nil ? .primary : .secondary, size: .big))
                .keyboardShortcut(.defaultAction)
                .accessibilityIdentifier("first-run-finish")
        }
        .padding(CastleSpace.pageMargin)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    /// "A machine for Docker": [Create Default Machine] Customize… with the recommended settings under it; while it is made, the step and the
    /// time in place; a failure says why with Try Again.
    @ViewBuilder
    private var machineRow: some View {
        let isDone = store.state.isDone(.machine)
        let isOpen = store.currentStep == .machine
        VStack(alignment: .leading, spacing: CastleSpace.xs) {
            FormControlRow("A machine for Docker", help: isDone ? store.state.machineLine : (store.isCreating ? nil : "None yet."), divider: true) {
                if isDone {
                    Image(systemName: "checkmark.circle.fill").foregroundStyle(p.greenInk).accessibilityLabel("Done").accessibilityIdentifier("first-run-done-machine")
                } else if !store.isCreating {
                    HStack(spacing: CastleSpace.s) {
                        Button("Customize…") { store.send(.customizeTapped) }.buttonStyle(.castle(.secondary, size: .small)).fixedSize()
                            .disabled(!isOpen).accessibilityIdentifier("first-run-customize")
                        Button(store.createError == nil ? "Create Default Machine" : "Try Again") { store.send(.createDefaultMachine) }
                            .buttonStyle(.castle(isOpen ? .primary : .secondary, size: .small)).fixedSize().disabled(!isOpen)
                            .accessibilityIdentifier("first-run-create-default")
                    }
                }
            }
            if !isDone {
                Group {
                    if store.isCreating {
                        progress
                    } else if let error = store.createError {
                        Text("Couldn't create default: \(error.message).").font(.castle(.caption)).foregroundStyle(p.redInk)
                            .fixedSize(horizontal: false, vertical: true).accessibilityIdentifier("first-run-create-failed")
                    } else {
                        Text(DefaultMachine.caption(hostMemoryBytes: store.hostMemoryBytes)).font(.castle(.caption)).foregroundStyle(p.text2)
                            .accessibilityIdentifier("first-run-create-caption")
                    }
                }
                .padding(.horizontal, CastleSpace.m).padding(.bottom, CastleSpace.s)
            }
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("first-run-step-machine")
    }

    private var progress: some View {
        let progress = store.state.createProgress
        return VStack(alignment: .leading, spacing: CastleSpace.xs) {
            Text(progress?.line ?? "Creating default… 0:00").font(.castle(.body, .medium)).foregroundStyle(p.text)
                .accessibilityIdentifier("first-run-progress-line")
            Group { if let fraction = progress?.fraction, progress?.current?.step == .download { Meter(fraction) } else { IndeterminateMeter() } }
            Text(progress.map { "\($0.footer) · Colima: \($0.lastLine ?? "…")" } ?? "The first machine takes 1 to 5 minutes.")
                .font(.castle(.caption)).foregroundStyle(p.text2).lineLimit(1)
                .accessibilityIdentifier("first-run-progress-footer")
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("first-run-progress")
    }

    @ViewBuilder
    private func stepRow(_ step: FirstRunFeature.State.Step, title: String, done: String, todo: String = "", button: String? = nil, action: FirstRunFeature.Action? = nil, id: String = "", divider: Bool = true) -> some View {
        let isDone = store.state.isDone(step)
        let isOpen = store.currentStep == step
        FormControlRow(title, help: isDone ? done : todo, divider: divider) {
            if isDone {
                Image(systemName: "checkmark.circle.fill").foregroundStyle(p.greenInk).accessibilityLabel("Done").accessibilityIdentifier("first-run-done-\(step)")
            } else if let button, let action {
                Button(button) { store.send(action) }.buttonStyle(.castle(isOpen ? .primary : .secondary, size: .small)).fixedSize().disabled(!isOpen)
                    .accessibilityIdentifier(id)
            }
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("first-run-step-\(step)")
    }
}
