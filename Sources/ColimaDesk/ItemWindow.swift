import CastleDesign
import ComposableArchitecture
import DeskKit
import FeatureContainers
import FeatureImages
import FeatureMachines
import FeatureVolumes
import SwiftUI

/// Open in New Window (parity C11, OrbStack's toolbar button and File > Open Container in New Window ⌘I): the selected container,
/// image, volume or machine in a window of its own that shows its detail; ⌘W closes it.
struct ItemWindowRef: Codable, Hashable, Sendable {
    enum Kind: String, Codable, Sendable { case container, image, volume, machine }

    var kind: Kind
    /// The container id, image row id, volume name or machine name.
    var id: String
    /// The machine the item lives on (the machine itself for a machine).
    var machine: String
    /// The window's title: the item's name.
    var title: String
}

enum ItemWindows {
    /// The thing the page on show has selected, as a window to open; nil when nothing is selected (the button and the menu item are off).
    static func ref(_ state: RootFeature.State) -> ItemWindowRef? {
        switch state.shell.page {
        case .containers:
            guard case let .container(id)? = state.containers.selection, let machine = state.shell.selectedMachine else { return nil }
            let name = state.containers.containers.first { $0.id == id }?.name ?? String(id.prefix(12))
            return ItemWindowRef(kind: .container, id: id, machine: machine, title: name)
        case .images:
            guard let row = state.images.selectedRow, let machine = state.shell.selectedMachine else { return nil }
            return ItemWindowRef(kind: .image, id: row.id, machine: machine, title: row.displayName)
        case .volumes:
            guard let volume = state.volumes.selected, let machine = state.shell.selectedMachine else { return nil }
            return ItemWindowRef(kind: .volume, id: volume.id, machine: machine, title: volume.name)
        case .machines:
            guard let name = state.machines.selectedMachine else { return nil }
            return ItemWindowRef(kind: .machine, id: name, machine: name, title: name)
        default:
            return nil
        }
    }

    /// The File menu item's title on the page on show, as OrbStack's "Open Container in New Window".
    static func menuTitle(_ page: Page) -> String {
        switch page {
        case .images: "Open Image in New Window"
        case .volumes: "Open Volume in New Window"
        case .machines: "Open Machine in New Window"
        default: "Open Container in New Window"
        }
    }
}

/// The store of one item window: the page's own feature over the app's clients, with its own shared values (the machine is the item's,
/// whatever the main window's picker says).
@MainActor
enum ItemWindowStore {
    case container(StoreOf<ContainersFeature>, id: String)
    case image(StoreOf<ImagesFeature>, id: String)
    case volume(StoreOf<VolumesFeature>, id: String)
    case machine(StoreOf<MachinesFeature>, name: String)

    static func make(_ ref: ItemWindowRef, clients: DeskClients?) -> ItemWindowStore {
        let storage = InMemoryStorage()
        withDependencies { $0.defaultInMemoryStorage = storage } operation: {
            @Shared(.selectedMachine) var machine
            @Shared(.engineState) var engine
            $machine.withLock { $0 = ref.machine }
            // The item was on screen in a running machine; a machine stopped since shows the page's own error.
            $engine.withLock { $0 = .running(machine: ref.machine) }
        }
        let setUp: (inout DependencyValues) -> Void = { values in
            clients?.install(into: &values)
            values.defaultInMemoryStorage = storage
            // Its folds and the Logs tab's wrap and text size in the app's settings store, as the main window's (never the standard domain).
            RootClients.installAppStorage(into: &values)
        }
        switch ref.kind {
        case .container:
            return .container(Store(initialState: ContainersFeature.State(), reducer: { ContainersFeature() }, withDependencies: setUp), id: ref.id)
        case .image:
            return .image(Store(initialState: ImagesFeature.State(), reducer: { ImagesFeature() }, withDependencies: setUp), id: ref.id)
        case .volume:
            return .volume(Store(initialState: VolumesFeature.State(), reducer: { VolumesFeature() }, withDependencies: setUp), id: ref.id)
        case .machine:
            return .machine(Store(initialState: MachinesFeature.State(), reducer: { MachinesFeature() }, withDependencies: setUp), name: ref.id)
        }
    }
}

/// The content of an item window: the page drawn detail-only (`detailWindow`), the item chosen once the page has read its list.
struct ItemWindowView: View {
    let ref: ItemWindowRef
    let appearance: DeskSettings.Appearance?
    @State private var item: ItemWindowStore

    init(ref: ItemWindowRef, appearance: DeskSettings.Appearance?, clients: DeskClients?) {
        self.ref = ref
        self.appearance = appearance
        _item = State(initialValue: ItemWindowStore.make(ref, clients: clients))
    }

    var body: some View {
        PaletteRoot {
            content
                .environment(\.detailWindow, true)
                .frame(minWidth: 560, minHeight: 480)
                .accessibilityElement(children: .contain)
                .accessibilityIdentifier("item-window-\(ref.kind.rawValue)")
        }
        .navigationTitle(ref.title)
        .preferredColorScheme(RootAppearance.colorScheme(appearance))
    }

    @ViewBuilder private var content: some View {
        switch item {
        case let .container(store, id):
            ContainersView(store: store)
                .onChange(of: store.hasLoaded, initial: true) { _, loaded in
                    if loaded, store.selection == nil, store.containers.contains(where: { $0.id == id }) { store.send(.selected(.container(id))) }
                }
                .onChange(of: store.containers.count) { _, _ in
                    if store.hasLoaded, store.selection == nil, store.containers.contains(where: { $0.id == id }) { store.send(.selected(.container(id))) }
                }
        case let .image(store, id):
            ImagesView(store: store)
                .onChange(of: store.phase == .loaded, initial: true) { _, loaded in
                    if loaded, store.selection == nil { store.send(.rowTapped(id)) }
                }
        case let .volume(store, id):
            VolumesView(store: store)
                .onChange(of: store.status == .loaded, initial: true) { _, loaded in
                    if loaded, store.selection == nil { store.send(.rowTapped(id)) }
                }
        case let .machine(store, name):
            MachinesView(store: store)
                .onChange(of: store.load == .loaded, initial: true) { _, loaded in
                    if loaded, store.selectedMachine != name { store.send(.select(name)) }
                }
        }
    }
}
