import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// The Machines page view. On the left the list, on the right the detail of the selected machine.
public struct MachinesView: View {
    let store: StoreOf<MachinesFeature>
    @Environment(\.palette) private var p

    public init(store: StoreOf<MachinesFeature>) {
        self.store = store
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            PageTitleRow("Machines", subtitle: store.subtitle) {
                Button { store.send(.newMachineTapped) } label: { Image(systemName: "plus") }
                    .buttonStyle(.castle(.secondary, size: .icon)).keyboardShortcut("n", modifiers: .command).help("New Machine")
                    .accessibilityLabel("New Machine").accessibilityIdentifier("machines-new")
                Button { store.send(.retry) } label: { Image(systemName: "arrow.clockwise") }
                    .buttonStyle(.castle(.secondary, size: .icon))
                    .accessibilityLabel("Refresh").accessibilityIdentifier("machines-refresh")
            }
            content
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(p.page)
        .confirmOverlay(isPresented: store.deleting != nil) { deleteDialog }
        .sheet(item: sheetBinding) { sheet in MachineSheetView(store: sheet) }
        .toast(store.toast)
        .task(id: store.toast) {
            guard store.toast != nil else { return }
            // A cancelled sleep (a newer toast replaced this one) must not dismiss the newer toast.
            guard (try? await Task.sleep(for: .seconds(4))) != nil else { return }
            store.send(.dismissToast)
        }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("page-machines")
        .onAppear { store.send(.onAppear); store.send(.startWatching) }
        .onDisappear { store.send(.onDisappear) }
    }

    private var sheetBinding: Binding<StoreOf<MachineSheetFeature>?> {
        Binding(get: { store.scope(state: \.sheet, action: \.sheet.presented) }, set: { if $0 == nil { store.send(.sheet(.dismiss)) } })
    }

    @ViewBuilder
    private var content: some View {
        switch store.load {
        case .loading:
            VStack(spacing: CastleSpace.m) {
                IndeterminateMeter().frame(width: 160)
                Text("Loading machines").font(.castle(.body)).foregroundStyle(p.text2)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .accessibilityIdentifier("machines-loading")
        case .notInstalled:
            NotInstalledScreen(id: "machines-not-installed") { store.send(.retry) }
        case let .failed(error):
            ErrorScreen(title: "Machines cannot be read", sentence: Sentences.ended(error.message + (error.recovery.map { ". \($0)" } ?? "")),
                        details: error.message, id: "machines-error") { store.send(.retry) }
        case .loaded where store.machines.isEmpty:
            EmptyListView(title: "No machines yet", sentence: "A machine is a Colima virtual machine that runs your containers.", button: "New Machine") { store.send(.newMachineTapped) }
                .accessibilityIdentifier("machines-empty")
        case .loaded:
            HStack(alignment: .top, spacing: 0) {
                MachinesListView(store: store).frame(width: 352)
                Rectangle().fill(p.sep).frame(width: 0.5)
                if let detail = store.scope(state: \.detail, action: \.detail) {
                    MachineDetailView(store: detail, page: store)
                } else {
                    Text("Select a machine").font(.castle(.body)).foregroundStyle(p.text2).frame(maxWidth: .infinity, maxHeight: .infinity)
                        .accessibilityIdentifier("machines-detail-empty")
                }
            }
        }
    }

    @ViewBuilder
    private var deleteDialog: some View {
        if let request = store.deleting {
            ConfirmDialog("Delete \(request.name)?",
                          message: "The machine and its virtual disk are removed. Containers inside it stop existing; images and volumes stay in the data disk unless you delete that too.",
                          confirmTitle: "Delete", isDestructive: true,
                          checkbox: ConfirmCheckbox("Also delete its data", isOn: request.withData) { store.send(.setDeleteWithData($0)) },
                          id: "machines-delete-dialog",
                          confirm: { store.send(.deleteConfirmed) }, cancel: { store.send(.deleteCancelled) })
        }
    }
}
