import CastleDesign
import SwiftUI

/// The empty state the Images, Volumes and Networks pages share: one title, one sentence, one button, always in the same layout.
/// Ids: `<page>-empty` for the group and `<page>-empty-action` for the button. The Images and Volumes pages may copy this file.
public struct ResourceEmptyState: View {
    public enum Resource: String, CaseIterable, Sendable {
        case images, volumes, networks
    }

    public enum Reason: Sendable {
        /// The machine is running and has none of this resource.
        case empty
        /// No machine is selected, or the selected one is stopped.
        case noMachine
    }

    let resource: Resource
    let reason: Reason
    let action: () -> Void

    public init(_ resource: Resource, reason: Reason = .empty, action: @escaping () -> Void = {}) {
        self.resource = resource
        self.reason = reason
        self.action = action
    }

    public static func title(_ resource: Resource, reason: Reason) -> String {
        switch reason {
        case .noMachine: "No machine running"
        case .empty: switch resource {
            case .images: "No images"
            case .volumes: "No volumes"
            case .networks: "No networks"
            }
        }
    }

    public static func sentence(_ resource: Resource, reason: Reason) -> String {
        switch reason {
        case .noMachine: "Start a machine to see its \(resource.rawValue)."
        case .empty: switch resource {
            case .images: "Pull an image and it shows up here."
            case .volumes: "A volume keeps a container's data after the container is gone."
            case .networks: "Create a network so containers can find each other by name."
            }
        }
    }

    public static func button(_ resource: Resource, reason: Reason) -> String {
        switch reason {
        case .noMachine: "Open Machines"
        case .empty: switch resource {
            case .images: "Pull Image"
            case .volumes: "New Volume"
            case .networks: "New Network"
            }
        }
    }

    @Environment(\.palette) private var p

    public var body: some View {
        VStack(spacing: CastleSpace.m) {
            Text(Self.title(resource, reason: reason)).font(.castle(.title, .semibold)).foregroundStyle(p.text).accessibilityAddTraits(.isHeader)
            Text(Self.sentence(resource, reason: reason)).font(.castle(.body)).foregroundStyle(p.text2).multilineTextAlignment(.center).fixedSize(horizontal: false, vertical: true)
            Button(Self.button(resource, reason: reason), action: action).buttonStyle(.castle(.primary, size: .big)).fixedSize().padding(.top, CastleSpace.xs)
                .accessibilityIdentifier("\(resource.rawValue)-empty-action")
        }
        .padding(CastleSpace.pageMargin)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(p.page)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("\(resource.rawValue)-empty")
    }
}
