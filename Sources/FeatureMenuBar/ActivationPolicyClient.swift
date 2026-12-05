import AppKit
import Dependencies
import DependenciesMacros

/// Sets the app's Dock presence. The app root applies it (through `MenuBarFeature.windowCountChanged`) whenever a window opens or closes.
@DependencyClient
public struct ActivationPolicyClient: Sendable {
    public var apply: @Sendable (_ policy: DockPolicy) async -> Void
}

extension ActivationPolicyClient: DependencyKey {
    public static let liveValue = ActivationPolicyClient(apply: { policy in
        await MainActor.run {
            NSApp.setActivationPolicy(policy == .regular ? .regular : .accessory)
            if policy == .regular { NSApp.activate() }
        }
    })
    public static let previewValue = ActivationPolicyClient(apply: { _ in })
    public static let testValue = ActivationPolicyClient()
}

extension DependencyValues {
    public var activationPolicy: ActivationPolicyClient {
        get { self[ActivationPolicyClient.self] }
        set { self[ActivationPolicyClient.self] = newValue }
    }
}
