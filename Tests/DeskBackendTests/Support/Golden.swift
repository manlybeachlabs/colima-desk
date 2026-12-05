import DeskKit
import Foundation

/// Recorded fake output (the busy-20 world of the fake Colima, cut down): what the ports return in the unit tests.
/// Kept as JSON text in Swift because the test target has no resources (Package.swift is shared).
enum Golden {
    static let machinesJSON = """
    [
      {"name": "default", "status": "running", "arch": "aarch64", "cpus": 4, "memoryBytes": 8589934592, "diskBytes": 107374182400,
       "runtime": "docker", "vmType": "vz", "mountType": "virtiofs", "kubernetes": false, "dockerSocket": "/tmp/dk-test/default/docker.sock"},
      {"name": "work", "status": "stopped", "arch": "aarch64", "cpus": 2, "memoryBytes": 2147483648, "diskBytes": 64424509440,
       "runtime": "docker", "vmType": "vz", "mountType": "virtiofs", "kubernetes": false}
    ]
    """

    static let containersJSON = """
    [
      {"id": "a1b2c3d4e5f60001", "name": "shop-web-1", "image": "nginx:1.27", "state": "running", "status": "Up 2 hours", "created": 0,
       "ports": [], "labels": {}, "composeProject": "shop", "composeService": "web", "health": "none", "restarts": 0, "networks": ["shop_default"], "mounts": []},
      {"id": "a1b2c3d4e5f60002", "name": "shop-db-1", "image": "postgres:16", "state": "running", "status": "Up 2 hours", "created": 0,
       "ports": [], "labels": {}, "composeProject": "shop", "composeService": "db", "health": "healthy", "restarts": 0, "networks": ["shop_default"], "mounts": []},
      {"id": "a1b2c3d4e5f60003", "name": "redis", "image": "redis:7", "state": "exited", "status": "Exited (0) 3 minutes ago", "created": 0,
       "ports": [], "labels": {}, "health": "none", "restarts": 0, "networks": ["bridge"], "mounts": []}
    ]
    """

    static let colimaStartLines = [
        "INFO[0000] starting colima",
        "INFO[0000] runtime: docker",
        "INFO[0001] starting ...                                   context=vm",
        "INFO[0012] provisioning ...                               context=docker",
        "INFO[0013] starting ...                                   context=docker",
        "INFO[0015] done",
    ]

    static var machines: [Machine] { decode(machinesJSON) }
    static var containers: [Container] { decode(containersJSON) }

    static func decode<T: Decodable>(_ json: String) -> T {
        let decoder = JSONDecoder()
        decoder.dateDecodingStrategy = .secondsSince1970
        return try! decoder.decode(T.self, from: Data(json.utf8))
    }
}
