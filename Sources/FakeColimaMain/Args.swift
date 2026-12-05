import Foundation

enum FlagKind { case bool, value, list }

struct Flags {
    var values: [String: [String]] = [:]
    var positional: [String] = []
    var afterDashes: [String] = []

    func has(_ n: String) -> Bool { values[n] != nil }
    func string(_ n: String) -> String? { values[n]?.last }
    func list(_ n: String) -> [String] { values[n] ?? [] }
    func bool(_ n: String) -> Bool? {
        guard let v = values[n]?.last else { return nil }
        return v != "false"
    }
}

let globalFlags: [String: (FlagKind, String?)] = [
    "profile": (.value, "p"), "verbose": (.bool, "v"), "very-verbose": (.bool, nil), "help": (.bool, "h"),
]

let startFlagSpec: [String: (FlagKind, String?)] = [
    "cpus": (.value, "c"), "memory": (.value, "m"), "disk": (.value, "d"), "root-disk": (.value, nil),
    "vm-type": (.value, "t"), "runtime": (.value, "r"), "kubernetes": (.bool, "k"), "kubernetes-version": (.value, nil),
    "vz-rosetta": (.bool, nil), "mount": (.list, "V"), "mount-type": (.value, nil), "network-address": (.bool, nil),
    "arch": (.value, "a"), "dns": (.list, "n"), "env": (.list, nil), "hostname": (.value, nil), "ssh-agent": (.bool, "s"),
    "port-forwarder": (.value, nil), "model-runner": (.bool, nil), "activate": (.bool, nil), "foreground": (.bool, "f"),
    "edit": (.bool, "e"), "layer": (.bool, nil), "cpu-type": (.value, nil), "disk-image": (.value, "i"),
    "nested-virtualization": (.bool, "z"), "save-config": (.bool, nil), "binfmt": (.bool, nil), "mount-inotify": (.bool, nil),
    "ssh-config": (.bool, nil), "ssh-port": (.value, nil), "gateway-address": (.value, nil), "dns-host": (.list, "H"),
    "kubernetes-disable": (.list, nil), "kubernetes-listen-port": (.value, nil),
]

func parseFlags(_ args: [String], spec extra: [String: (FlagKind, String?)], command: String) -> Flags {
    var spec = globalFlags
    for (k, v) in extra { spec[k] = v }
    var shorts: [String: String] = [:]
    for (k, v) in spec { if let s = v.1 { shorts[s] = k } }
    var f = Flags()
    var i = 0
    func fail(_ m: String) -> Never {
        FileHandle.standardError.write(Data("Error: \(m)\nRun 'colima \(command) --help' for usage.\n".utf8))
        exit(1)
    }
    while i < args.count {
        let a = args[i]
        i += 1
        if a == "--" { f.afterDashes = Array(args[i...]); break }
        if a.hasPrefix("--") || (a.hasPrefix("-") && a.count > 1) {
            var name = a.hasPrefix("--") ? String(a.dropFirst(2)) : String(a.dropFirst())
            var inline: String?
            if let eq = name.firstIndex(of: "=") { inline = String(name[name.index(after: eq)...]); name = String(name[..<eq]) }
            if !a.hasPrefix("--") {
                guard let long = shorts[name] else { fail("unknown shorthand flag: '\(name)' in -\(name)") }
                name = long
            }
            guard let (kind, _) = spec[name] else { fail("unknown flag: --\(name)") }
            switch kind {
            case .bool: f.values[name, default: []].append(inline ?? "true")
            case .value, .list:
                if let inline { f.values[name, default: []].append(inline) }
                else if i < args.count { f.values[name, default: []].append(args[i]); i += 1 }
                else { fail("flag needs an argument: --\(name)") }
            }
        } else {
            f.positional.append(a)
        }
    }
    return f
}
