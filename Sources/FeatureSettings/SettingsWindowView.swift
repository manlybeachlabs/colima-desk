import CastleDesign
import ComposableArchitecture
import DeskKit
import SwiftUI

/// Settings in its own window (D-033, contract `settings`): 650 x 640, a 150-wide pane sidebar on the left, the pane on the right under its name.
/// The panes are the page's (`SettingsGeneralPane`, ...); the ids stay the same, so the smoke flow drives the window as it drove the page.
public struct SettingsWindowView: View {
    @Environment(\.palette) private var p
    let store: StoreOf<SettingsFeature>

    public static let size = CGSize(width: 650, height: 640)
    public static let sidebarWidth: CGFloat = 150
    /// The band at the top of the window where the traffic lights sit (the title bar is hidden: the window is 640 high in all, as in the reference).
    public static let titleBand: CGFloat = 52

    public init(store: StoreOf<SettingsFeature>) {
        self.store = store
    }

    public var body: some View {
        HStack(spacing: 0) {
            VStack(alignment: .leading, spacing: 2) {
                ForEach(SettingsFeature.State.Pane.allCases, id: \.self) { pane in
                    SidebarRow(pane.title, symbol: pane.symbol, selected: store.pane == pane) { store.send(.selectPane(pane)) }
                        .accessibilityIdentifier("settings-show-\(pane.rawValue)")
                }
                Spacer(minLength: 0)
            }
            .padding(.horizontal, CastleSpace.s).padding(.top, Self.titleBand)
            .frame(width: Self.sidebarWidth).frame(maxHeight: .infinity)
            .background(p.sidebar.ignoresSafeArea())
            .accessibilityElement(children: .contain).accessibilityIdentifier("settings-tabs")
            Rectangle().fill(p.sep).frame(width: 1).ignoresSafeArea()
            VStack(alignment: .leading, spacing: 0) {
                // The pane's name sits over the content column, level with the traffic lights, not over the sidebar.
                Text(store.pane.title).font(.castle(.title, .semibold)).foregroundStyle(p.text).lineLimit(1)
                    .accessibilityAddTraits(.isHeader).accessibilityIdentifier("settings-title")
                    .padding(.horizontal, 20).frame(height: Self.titleBand, alignment: .leading)
                content.frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            }
        }
        .frame(width: Self.size.width, height: Self.size.height)
        .background(p.page)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("page-settings")
        .onAppear { store.send(.onAppear) }
        .sheet(isPresented: Binding(get: { store.showsLicences }, set: { store.send(.showLicences($0)) })) {
            PaletteRoot {
                LicensesSheetView(store.licences, toggle: { store.send(.toggleLicence($0)) }, close: { store.send(.showLicences(false)) })
            }
        }
        .preferredColorScheme(scheme)
        .toast(store.toast)
        .navigationTitle(store.pane.title)
    }

    private var scheme: ColorScheme? {
        switch store.settings.appearance {
        case .system: nil
        case .light: .light
        case .dark: .dark
        }
    }

    @ViewBuilder private var content: some View {
        switch store.load {
        case .loading:
            VStack(spacing: CastleSpace.m) {
                IndeterminateMeter().frame(width: 160)
                Text("Loading settings…").font(.castle(.body)).foregroundStyle(p.text2)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .accessibilityIdentifier("settings-loading")
        case let .failed(error):
            ErrorScreen(title: "Settings could not be loaded", sentence: error.message, details: error.recovery, id: "settings-error") { store.send(.reload) }
        case .loaded:
            CastleScroll {
                VStack(alignment: .leading, spacing: 0) {
                    switch store.pane {
                    case .general: SettingsGeneralPane(store: store)
                    case .colima: SettingsColimaPane(store: store)
                    case .docker: SettingsDockerPane(store: store)
                    case .about: SettingsAboutPane(store: store)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .topLeading)
                
                .padding(.horizontal, 20).padding(.bottom, 20)
                .accessibilityElement(children: .contain).accessibilityIdentifier("settings-pane-\(store.pane.rawValue)")
            }
        }
    }
}
