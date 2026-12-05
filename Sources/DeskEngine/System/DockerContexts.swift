import DeskKit
import Foundation

/// Docker contexts without the docker CLI: `currentContext` of `$DOCKER_CONFIG/config.json` and the contexts store
/// `contexts/meta/<sha256 of the name>/meta.json`. The implicit `default` context always exists.
struct DockerContexts: Sendable {
    let directory: String
    let defaultEndpoint: String
    /// The docker CLI's own order (S20): DOCKER_CONTEXT, then DOCKER_HOST (which means `default`), then `currentContext` of the config file.
    let contextVariable: String?
    let hostIsSet: Bool

    init(environment: HostEnvironment) {
        directory = environment.dockerConfigDirectory
        let host = environment.variables["DOCKER_HOST"]
        defaultEndpoint = (host?.isEmpty == false ? host : nil) ?? "unix:///var/run/docker.sock"
        hostIsSet = host?.isEmpty == false
        let context = environment.variables["DOCKER_CONTEXT"]
        contextVariable = context?.isEmpty == false ? context : nil
    }

    private var configURL: URL { URL(fileURLWithPath: directory + "/config.json") }

    static func metaFolder(for name: String) -> String {
        SHA256Hex.hex(name)
    }

    func current() throws -> String {
        if let contextVariable { return contextVariable }
        if hostIsSet { return "default" }   // docker: "DOCKER_HOST environment variable overrides the active context"
        let name = try readConfig()["currentContext"] as? String
        return name?.isEmpty == false ? name! : "default"
    }

    func list() throws -> [DeskContext] {
        let current = try current()
        var found: [DeskContext] = [DeskContext(name: "default", endpoint: defaultEndpoint, isCurrent: current == "default")]
        let meta = directory + "/contexts/meta"
        let folders = ((try? FileManager.default.contentsOfDirectory(atPath: meta)) ?? []).sorted()
        var contexts: [DeskContext] = []
        for folder in folders {
            guard let data = FileManager.default.contents(atPath: "\(meta)/\(folder)/meta.json"),
                  let json = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                  let name = json["Name"] as? String, !name.isEmpty, name != "default" else { continue }
            let docker = (json["Endpoints"] as? [String: Any])?["docker"] as? [String: Any]
            contexts.append(DeskContext(name: name, endpoint: docker?["Host"] as? String ?? "", isCurrent: name == current))
        }
        found += contexts.sorted { $0.name < $1.name }
        return found
    }

    func use(_ name: String) throws {
        guard try list().contains(where: { $0.name == name }) else {
            throw DeskError(.invalidInput, "No Docker context named \(name)", recovery: "Choose one of the contexts listed by `cdesk context show`")
        }
        var config = try readConfig()
        if name == "default" { config.removeValue(forKey: "currentContext") } else { config["currentContext"] = name }
        try writeConfig(config)
    }

    private func readConfig() throws -> [String: Any] {
        guard let data = FileManager.default.contents(atPath: configURL.path), !data.isEmpty else { return [:] }
        guard let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw DeskError(.invalidInput, "The Docker config file is not valid JSON", recovery: "Fix or remove \(configURL.path)")
        }
        return object
    }

    private func writeConfig(_ config: [String: Any]) throws {
        do {
            try FileManager.default.createDirectory(atPath: directory, withIntermediateDirectories: true)
            let data = try JSONSerialization.data(withJSONObject: config, options: [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes])
            try data.write(to: configURL, options: .atomic)
        } catch {
            throw DeskError(.permissionDenied, "Cannot write the Docker config file", recovery: "Check the permissions of \(directory)")
        }
    }
}
