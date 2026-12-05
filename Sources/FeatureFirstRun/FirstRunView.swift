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
                Text(store.currentStep == nil ? "Everything is ready." : "Three things to check before you start.").font(.castle(.body)).foregroundStyle(p.text2)
            }
            RowsCard {
                stepRow(.colima, title: "Colima is installed", done: store.colimaPath ?? store.settings.colimaPath ?? "", divider: false)
                stepRow(.machine, title: "A machine to run containers", done: store.machines.joined(separator: ", "), todo: "No machine yet.",
                        button: "Create “default”", action: .createDefaultMachine, id: "first-run-create")
                stepRow(.docker, title: "Docker uses Colima", done: store.contexts.first(where: \.isCurrent)?.name ?? "",
                        todo: store.contexts.first(where: \.isCurrent).map { "Docker uses “\($0.name)”, not Colima." } ?? "Docker has no current context.",
                        button: "Switch to Colima", action: .switchToColima, id: "first-run-switch")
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
