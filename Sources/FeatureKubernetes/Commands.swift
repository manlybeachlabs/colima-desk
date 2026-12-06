import DeskKit

/// The menu commands the Kubernetes page adds (ids are `kubernetes-<action>`).
public enum KubernetesCommands {
    public static let commands: [DeskMenuCommand] = [
        DeskMenuCommand(id: "kubernetes-refresh", title: "Refresh Kubernetes", menu: .view, key: "r"),
        DeskMenuCommand(id: "kubernetes-pods", title: "Show Pods", menu: .view, key: "1", modifiers: ["command", "option"]),
        DeskMenuCommand(id: "kubernetes-services", title: "Show Services", menu: .view, key: "2", modifiers: ["command", "option"]),
        DeskMenuCommand(id: "kubernetes-logs", title: "Show Pod Logs", menu: .container, key: "l"),
        DeskMenuCommand(id: "kubernetes-delete", title: "Delete Pod", menu: .container, key: "\u{7F}"),
        DeskMenuCommand(id: "kubernetes-terminal", title: "Open Pod Terminal", menu: .container),
    ]
}
