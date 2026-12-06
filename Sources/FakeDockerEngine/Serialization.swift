import Foundation

extension FakeWorld {
    var apiVersion: String { "1.47" }
    var serverVersion: String { "27.3.1" }
    var kernelVersion: String { "6.8.0-51-generic" }

    func statusText(_ c: FakeContainer) -> String {
        let t = now()
        switch c.state {
        case "running": return "Up " + FakeUtil.humanAge(t.timeIntervalSince(c.startedAt ?? t)) + (c.health.map { " (\($0))" } ?? "")
        case "paused": return "Up " + FakeUtil.humanAge(t.timeIntervalSince(c.startedAt ?? t)) + " (Paused)"
        case "created": return "Created"
        default: return "Exited (\(c.exitCode)) " + FakeUtil.humanAge(t.timeIntervalSince(c.finishedAt ?? t)) + " ago"
        }
    }

    func portsJSON(_ c: FakeContainer) -> [[String: Any]] {
        guard c.state == "running" else { return c.ports.map { ["PrivatePort": $0.privatePort, "Type": $0.type] } }
        return c.ports.map { p in
            var d: [String: Any] = ["PrivatePort": p.privatePort, "Type": p.type]
            if let pub = p.publicPort { d["IP"] = p.hostIP; d["PublicPort"] = pub }
            return d
        }
    }

    func mountsJSON(_ c: FakeContainer) -> [[String: Any]] {
        c.mounts.map { m in
            var d: [String: Any] = ["Type": m.type, "Source": m.source, "Destination": m.destination, "Mode": "z", "RW": true, "Propagation": "rprivate"]
            if let n = m.name { d["Name"] = n; d["Driver"] = "local" }
            return d
        }
    }

    func networkSettings(_ c: FakeContainer) -> [String: Any] {
        var nets: [String: Any] = [:]
        for n in c.networks {
            let net = networks.first { $0.name == n }
            nets[n] = [
                "NetworkID": net?.id ?? "", "EndpointID": c.state == "running" ? FakeUtil.hash("ep-\(c.id)-\(n)") : "",
                "Gateway": c.state == "running" ? net?.gateway ?? "" : "", "IPAddress": c.state == "running" ? c.ip : "",
                "IPPrefixLen": c.state == "running" ? 16 : 0, "IPv6Gateway": "", "GlobalIPv6Address": "", "GlobalIPv6PrefixLen": 0,
                "MacAddress": c.state == "running" ? "02:42:ac:11:00:02" : "", "Aliases": NSNull(), "DriverOpts": NSNull(),
            ] as [String: Any]
        }
        return nets
    }

    func containerSummary(_ c: FakeContainer) -> [String: Any] {
        [
            "Id": c.id, "Names": ["/" + c.name], "Image": c.image, "ImageID": c.imageID,
            "Command": c.cmd.joined(separator: " "), "Created": Int(c.created.timeIntervalSince1970),
            "Ports": portsJSON(c), "Labels": c.labels, "State": c.state, "Status": statusText(c),
            "HostConfig": ["NetworkMode": c.networks.first ?? "bridge"],
            "NetworkSettings": ["Networks": networkSettings(c)],
            "Mounts": mountsJSON(c),
        ]
    }

    func containerInspect(_ c: FakeContainer) -> [String: Any] {
        let running = c.state == "running"
        var bindings: [String: Any] = [:]
        var exposed: [String: Any] = [:]
        var portMap: [String: Any] = [:]
        for p in c.ports {
            let key = "\(p.privatePort)/\(p.type)"
            exposed[key] = [String: Any]()
            if let pub = p.publicPort {
                bindings[key] = [["HostIp": p.hostIP == "0.0.0.0" ? "" : p.hostIP, "HostPort": String(pub)]]
                portMap[key] = running ? [["HostIp": p.hostIP, "HostPort": String(pub)]] : NSNull()
            } else {
                portMap[key] = NSNull()
            }
        }
        var settings = networkSettings(c)
        _ = settings
        settings = [:]
        let ns: [String: Any] = [
            "Bridge": "", "SandboxID": running ? FakeUtil.hash("sandbox-" + c.id) : "", "SandboxKey": running ? "/var/run/docker/netns/\(c.id.prefix(12))" : "",
            "Ports": portMap, "Networks": networkSettings(c), "Gateway": running ? "172.17.0.1" : "", "IPAddress": running ? c.ip : "",
            "IPPrefixLen": running ? 16 : 0, "MacAddress": running ? "02:42:ac:11:00:02" : "",
        ]
        return [
            "Id": c.id, "Created": FakeUtil.iso(c.created), "Path": c.cmd.first ?? "", "Args": Array(c.cmd.dropFirst()),
            "State": [
                "Status": c.state, "Running": running, "Paused": c.state == "paused", "Restarting": false, "OOMKilled": false,
                "Dead": false, "Pid": running ? 4200 + c.cpuSeed : 0, "ExitCode": running ? 0 : c.exitCode, "Error": "",
                "StartedAt": c.startedAt.map(FakeUtil.iso) ?? "0001-01-01T00:00:00Z",
                "FinishedAt": running ? "0001-01-01T00:00:00Z" : (c.finishedAt.map(FakeUtil.iso) ?? "0001-01-01T00:00:00Z"),
            ].merging(c.health.map { ["Health": ["Status": $0, "FailingStreak": $0 == "unhealthy" ? 3 : 0, "Log": [Any]()] as [String: Any]] } ?? [:]) { a, _ in a } as [String: Any],
            "Image": c.imageID,
            "ResolvConfPath": "/var/lib/docker/containers/\(c.id)/resolv.conf",
            "HostnamePath": "/var/lib/docker/containers/\(c.id)/hostname",
            "HostsPath": "/var/lib/docker/containers/\(c.id)/hosts",
            "LogPath": "/var/lib/docker/containers/\(c.id)/\(c.id)-json.log",
            "Name": "/" + c.name, "RestartCount": c.restartCount, "Driver": "overlay2", "Platform": "linux",
            "MountLabel": "", "ProcessLabel": "", "AppArmorProfile": "",
            "HostConfig": [
                "NetworkMode": c.networks.first ?? "bridge", "PortBindings": bindings,
                "RestartPolicy": ["Name": c.restartPolicy ?? "no", "MaximumRetryCount": 0], "AutoRemove": c.autoRemove ?? false, "Privileged": c.privileged ?? false,
                "Memory": 0, "NanoCpus": 0,
            ] as [String: Any],
            "GraphDriver": ["Name": "overlay2", "Data": [String: String]()] as [String: Any],
            "Mounts": mountsJSON(c),
            "Config": [
                "Hostname": String(c.id.prefix(12)), "Domainname": "", "User": "", "AttachStdin": false, "AttachStdout": true,
                "AttachStderr": true, "ExposedPorts": exposed, "Tty": c.tty, "OpenStdin": c.tty, "StdinOnce": false,
                "Env": c.env, "Cmd": c.cmd, "Image": c.image, "Volumes": NSNull(), "WorkingDir": c.workingDir ?? "/", "Entrypoint": c.entrypoint.map { $0 as Any } ?? NSNull(),
                "Labels": c.labels,
            ] as [String: Any],
            "NetworkSettings": ns,
        ]
    }

    func imageSummary(_ img: FakeImage) -> [String: Any] {
        [
            "Id": img.id, "ParentId": "", "RepoTags": img.tags.isEmpty ? ["<none>:<none>"] : img.tags,
            "RepoDigests": img.digests.isEmpty ? ["<none>@<none>"] : img.digests,
            "Created": Int(img.created.timeIntervalSince1970), "Size": img.size, "SharedSize": -1, "VirtualSize": img.size,
            "Labels": img.labels.isEmpty ? NSNull() : img.labels as Any, "Containers": containers.filter { $0.imageID == img.id }.count,
        ]
    }

    func imageInspect(_ img: FakeImage) -> [String: Any] {
        [
            "Id": img.id, "RepoTags": img.tags, "RepoDigests": img.digests, "Parent": "", "Comment": "",
            "Created": FakeUtil.iso(img.created), "Architecture": img.arch ?? "arm64", "Os": "linux", "Size": img.size, "VirtualSize": img.size,
            "Config": ["Env": ["PATH=/usr/local/bin:/usr/bin:/bin"], "Cmd": ["/bin/sh"], "Labels": NSNull(),
                       "ExposedPorts": FakeWorld.exposedPorts(img.tags.first ?? "")] as [String: Any],
            "RootFS": ["Type": "layers", "Layers": [img.id]] as [String: Any],
        ]
    }

    func volumeJSON(_ v: FakeVolume, usage: Bool = false) -> [String: Any] {
        var d: [String: Any] = [
            "Name": v.name, "Driver": "local", "Mountpoint": "/var/lib/docker/volumes/\(v.name)/_data",
            "CreatedAt": FakeUtil.iso(v.created).replacingOccurrences(of: ".000000000Z", with: "Z"), "Labels": v.labels, "Scope": "local",
            "Options": NSNull(),
        ]
        if usage { d["UsageData"] = ["Size": v.size, "RefCount": volumeRefCount(v.name)] }
        return d
    }

    func networkJSON(_ n: FakeNetwork) -> [String: Any] {
        var members: [String: Any] = [:]
        for c in containers where c.state == "running" && c.networks.contains(n.name) {
            members[c.id] = ["Name": c.name, "EndpointID": FakeUtil.hash("ep-\(c.id)-\(n.name)"), "MacAddress": "02:42:ac:11:00:02", "IPv4Address": c.ip + "/16", "IPv6Address": ""]
        }
        let config: [[String: Any]] = n.subnet.isEmpty ? [] : [["Subnet": n.subnet, "Gateway": n.gateway]]
        return [
            "Name": n.name, "Id": n.id, "Created": FakeUtil.iso(n.created), "Scope": "local", "Driver": n.driver,
            "EnableIPv6": n.ipv6 ?? false, "IPAM": ["Driver": "default", "Options": NSNull(), "Config": config] as [String: Any],
            "Internal": false, "Attachable": false, "Ingress": false, "ConfigFrom": ["Network": ""], "ConfigOnly": false,
            "Containers": members, "Options": n.predefined && n.name == "bridge" ? ["com.docker.network.bridge.default_bridge": "true", "com.docker.network.bridge.name": "docker0"] : [String: String](),
            "Labels": n.labels,
        ]
    }

    func eventJSON(_ e: FakeEvent) -> [String: Any] {
        var attrs = e.attributes
        if attrs["name"] == nil, e.type == "image" { attrs["name"] = e.id }
        var d: [String: Any] = [
            "Type": e.type, "Action": e.action, "Actor": ["ID": e.id, "Attributes": attrs] as [String: Any],
            "scope": "local", "time": Int(e.time.timeIntervalSince1970), "timeNano": Int64(e.time.timeIntervalSince1970 * 1_000_000_000),
        ]
        if e.type == "container" || e.type == "image" { d["status"] = e.action; d["id"] = e.id }
        if let f = e.from { d["from"] = f }
        return d
    }

    func infoJSON() -> [String: Any] {
        let running = containers.filter { $0.state == "running" }.count
        let paused = containers.filter { $0.state == "paused" }.count
        return [
            "ID": FakeUtil.hash("engine-" + machine.profile).prefix(36).description, "Containers": containers.count,
            "ContainersRunning": running, "ContainersPaused": paused, "ContainersStopped": containers.count - running - paused,
            "Images": images.count, "Driver": "overlay2", "DriverStatus": [["Backing Filesystem", "extfs"]],
            "Plugins": ["Volume": ["local"], "Network": ["bridge", "host", "null"], "Log": ["json-file", "local"]] as [String: Any],
            "MemoryLimit": true, "SwapLimit": false, "KernelMemoryTCP": false, "CpuCfsPeriod": true, "CpuCfsQuota": true,
            "OomKillDisable": true, "IPv4Forwarding": true, "LoggingDriver": "json-file", "CgroupDriver": "systemd", "CgroupVersion": "2",
            "NFd": 40 + running, "NGoroutines": 60 + running * 4, "SystemTime": FakeUtil.iso(now()), "NEventsListener": 0,
            "KernelVersion": kernelVersion, "OperatingSystem": "Ubuntu 24.04.1 LTS", "OSVersion": "24.04", "OSType": "linux",
            "Architecture": machine.arch, "NCPU": machine.cpus, "MemTotal": machine.memory, "DockerRootDir": "/var/lib/docker",
            "Name": "colima" + (machine.profile == "default" ? "" : "-" + machine.profile), "ServerVersion": serverVersion,
            "DefaultRuntime": "runc", "Runtimes": ["runc": ["path": "runc"]],
            "LiveRestoreEnabled": false, "Isolation": "", "InitBinary": "docker-init", "SecurityOptions": ["name=apparmor", "name=seccomp,profile=builtin", "name=cgroupns"],
            "Warnings": NSNull(),
        ]
    }

    func versionJSON() -> [String: Any] {
        [
            "Platform": ["Name": "Docker Engine - Community"],
            "Components": [["Name": "Engine", "Version": serverVersion, "Details": ["ApiVersion": apiVersion, "Arch": "arm64", "Experimental": "false", "GitCommit": "41ca978", "GoVersion": "go1.22.7", "KernelVersion": kernelVersion, "MinAPIVersion": "1.24", "Os": "linux"]]],
            "Version": serverVersion, "ApiVersion": apiVersion, "MinAPIVersion": "1.24", "GitCommit": "41ca978",
            "GoVersion": "go1.22.7", "Os": "linux", "Arch": "arm64", "KernelVersion": kernelVersion, "BuildTime": "2024-09-20T11:39:19.000000000+00:00",
        ]
    }

    func diskUsageJSON() -> [String: Any] {
        let imgs = images.map { imageSummary($0) }
        let layers = images.reduce(Int64(0)) { $0 + $1.size }
        let conts = containers.map { c -> [String: Any] in
            var s = containerSummary(c)
            s["SizeRw"] = c.sizeRw
            s["SizeRootFs"] = images.first { $0.id == c.imageID }?.size ?? 0
            return s
        }
        return [
            "LayersSize": layers, "Images": imgs, "Containers": conts,
            "Volumes": volumes.map { volumeJSON($0, usage: true) }, "BuilderSize": 0, "BuildCache": [Any](),
        ]
    }
}

extension FakeWorld {
    /// The ports an image of this repository exposes (`EXPOSE` of the official images); `[:]` for the rest.
    static func exposedPorts(_ tag: String) -> [String: [String: String]] {
        let repository = String(tag.split(separator: ":").first ?? "").split(separator: "/").last.map(String.init) ?? ""
        let ports: [String: [String]] = ["nginx": ["80/tcp"], "postgres": ["5432/tcp"], "redis": ["6379/tcp"], "mysql": ["3306/tcp", "33060/tcp"],
                                         "httpd": ["80/tcp"], "wordpress": ["80/tcp"], "grafana": ["3000/tcp"], "prometheus": ["9090/tcp"]]
        return Dictionary(uniqueKeysWithValues: (ports[repository] ?? []).map { ($0, [String: String]()) })
    }
}
