import DeskKit
import FeatureCommands
import FeatureContainers
import FeatureFirstRun
import FeatureImages
import FeatureKubernetes
import FeatureMachines
import FeatureMenuBar
import FeatureMonitor
import FeatureNetworks
import FeatureSettings
import FeatureShell
import FeatureVolumes

/// Every menu command the features declare, the page each one belongs to and the one dispatch that turns a chosen command into an action of
/// that page's reducer. The shell's own items (`ShellMenuCommands`) and the menu bar's Open item are drawn by their owners.
enum RootCommands {
    static let all: [DeskMenuCommand] = ShellCommands.commands + ContainersCommands.commands + LogsCommands.commands + MachinesCommands.commands
        + ImagesCommands.commands + VolumesCommands.commands + NetworksCommands.commands + KubernetesCommands.commands + MonitorCommands.commands
        + CommandsCommands.commands + SettingsCommands.commands + FirstRunCommands.commands + MenuBarCommands.commands

    /// The commands the root draws in the menus (the shell and the menu bar draw theirs).
    static var menuItems: [DeskMenuCommand] {
        let drawnElsewhere = Set(ShellCommands.commands.map(\.id) + MenuBarCommands.commands.map(\.id))
        return all.filter { !drawnElsewhere.contains($0.id) }
    }

    /// The page a command acts on; nil for a command that works on every page.
    static func page(of id: String) -> Page? {
        if id.hasPrefix("containers-") || id.hasPrefix("logs-") { return .containers }
        if id.hasPrefix("machines-") { return .machines }
        if id.hasPrefix("networks.") || id.hasPrefix("networks-") { return .networks }
        if id.hasPrefix("images.") || id.hasPrefix("images-") { return .images }
        if id.hasPrefix("volumes.") || id.hasPrefix("volumes-") { return .volumes }
        if id.hasPrefix("kubernetes.") || id.hasPrefix("kubernetes-") || id.hasPrefix("pods-") || id.hasPrefix("services-") { return .kubernetes }
        if id.hasPrefix("monitor.") { return .monitor }
        if id.hasPrefix("settings.pane.") { return .settings }
        return nil
    }

    /// A key and its modifiers, to find two commands on one shortcut.
    static func chord(_ command: DeskMenuCommand) -> String? {
        command.key.map { "\(command.modifiers.sorted().joined(separator: "+"))+\($0.lowercased())" }
    }

    /// The commands that get their key equivalent on `page`: a command of another page keeps its item (disabled) but not its key, and of two
    /// active commands on the same keys the first one listed keeps them (the shell's Command 1 to 9, Command comma and its sidebar toggle first).
    static func keyed(on page: Page) -> Set<String> {
        var taken = Set(ShellCommands.commands.compactMap(chord))
        taken.insert("command+,")
        var result: Set<String> = []
        for command in menuItems where isActive(command.id, on: page) {
            guard let key = chord(command), !taken.contains(key) else { continue }
            taken.insert(key)
            result.insert(command.id)
        }
        return result
    }

    static func isActive(_ id: String, on page: Page) -> Bool {
        Self.page(of: id).map { $0 == page } ?? true
    }

    /// The Containers detail tab a command acts on (Logs, Files, Stats); nil for a command of the whole page.
    static func tabOfCommand(_ id: String) -> DetailFeature.Tab? {
        if id.hasPrefix("logs-") { return .logs }
        if id.hasPrefix("containers-files-") { return .files }
        if id.hasPrefix("containers-stats-") { return .stats }
        return nil
    }

    /// A menu item is on when its page shows and, for a command of a Containers tab, that tab shows (Containers 12).
    static func isEnabled(_ id: String, on page: Page, containersTab: DetailFeature.Tab?) -> Bool {
        guard isActive(id, on: page) else { return false }
        guard let tab = tabOfCommand(id) else { return true }
        return containersTab == tab
    }

    /// The action a chosen command sends; nil when it has nothing to act on (no selection, page not loaded).
    static func dispatch(_ id: String, state: RootFeature.State) -> RootFeature.Action? {
        switch page(of: id) {
        case .containers?:
            return .containers(.menuCommand(id))
        case .machines?:
            let selected = state.machines.selectedMachine
            switch id {
            case "machines-new": return .machines(.newMachineTapped)
            case "machines-refresh": return .machines(.retry)
            case "machines-start": return selected.map { .machines(.lifecycle(.start, $0)) }
            case "machines-stop": return selected.map { .machines(.lifecycle(.stop, $0)) }
            case "machines-restart": return selected.map { .machines(.lifecycle(.restart, $0)) }
            case "machines-delete": return selected.map { .machines(.deleteTapped($0)) }
            default: return nil
            }
        case .images?:
            return .images(.menuCommand(id))
        case .networks?:
            switch id {
            case "networks.new": return .networks(.newTapped)
            case "networks.prune": return .networks(.pruneTapped)
            case "networks.refresh": return .networks(.refreshTapped)
            default: return nil
            }
        case .volumes?:
            switch id {
            case "volumes.new": return .volumes(.newVolumeTapped)
            case "volumes.prune": return .volumes(.pruneTapped)
            case "volumes.copy-mountpoint": return state.volumes.selection == nil ? nil : .volumes(.copyMountpointTapped)
            case "volumes.delete": return state.volumes.selection.map { .volumes(.deleteTapped($0)) }
            default: return nil
            }
        case .kubernetes?:
            return .kubernetes(.menuCommand(id))
        case .monitor?:
            switch id {
            case "monitor.pause": return .monitor(.pauseToggled)
            case "monitor.refresh": return .monitor(.refreshTapped)
            case "monitor.open": return .monitor(.openTapped)
            default: return nil
            }
        case .settings?:
            return SettingsCommands.pane(forCommand: id).map { .settings(.selectPane($0)) }
        default:
            if id == "commands.copyDockerContext", let command = state.commands.copyDockerContextCommand {
                return .commands(.copyTapped(id: "docker-context", command: command))
            }
            return nil
        }
    }
}
