import Foundation

/// Routes Engine API requests to the fake world.
public final class FakeDockerHandler: @unchecked Sendable {
    let world: FakeWorld
    /// Seconds between log, stats and ticker updates.
    public var tickInterval: TimeInterval = 1.0

    public init(world: FakeWorld) { self.world = world }

    static func stripVersion(_ path: String) -> String {
        guard path.hasPrefix("/v"), let r = path.range(of: #"^/v\d+\.\d+"#, options: .regularExpression) else { return path }
        return String(path[r.upperBound...])
    }

    func ms(_ interval: TimeInterval) -> Int32 { Int32(max(1, interval * 1000)) }

    public func handle(_ req: FakeHTTPRequest, _ conn: FakeConnection) -> Bool {
        let path = Self.stripVersion(req.path)
        let head = req.method == "HEAD"
        let method = head ? "GET" : req.method
        let seg = path.split(separator: "/").map(String.init)

        if path == "/_ping" {
            conn.respond(200, contentType: "text/plain; charset=utf-8", body: Data("OK".utf8), headers: [("Cache-Control", "no-cache, no-store, must-revalidate"), ("Pragma", "no-cache")], head: head)
            return true
        }
        if world.scenario == .error {
            conn.respondError(500, "fake engine failure (scenario error)")
            return true
        }
        switch (method, seg.first ?? "") {
        case ("GET", "version"): conn.respondJSON(200, world.locked { world.versionJSON() })
        case ("GET", "info"): conn.respondJSON(200, world.locked { world.infoJSON() })
        case ("GET", "system") where seg.count == 2 && seg[1] == "df":
            conn.respondJSON(200, world.locked { world.diskUsageJSON() })
        case (_, "containers"): return containers(method: method, seg: seg, req: req, conn: conn, head: head)
        case (_, "exec"): return execRoutes(method: method, seg: seg, req: req, conn: conn)
        case (_, "images"): return images(method: method, seg: seg, req: req, conn: conn)
        case (_, "volumes"): return volumes(method: method, seg: seg, req: req, conn: conn)
        case (_, "networks"): return networks(method: method, seg: seg, req: req, conn: conn)
        case ("GET", "events"): events(req, conn); return false
        default: conn.respondError(404, "page not found")
        }
        return true
    }

    // MARK: Filters

    func filters(_ req: FakeHTTPRequest) -> [String: [String]] {
        guard let raw = req.query["filters"], !raw.isEmpty, let obj = try? JSONSerialization.jsonObject(with: Data(raw.utf8)) else { return [:] }
        var out: [String: [String]] = [:]
        if let d = obj as? [String: [String]] { return d }
        if let d = obj as? [String: [String: Bool]] { for (k, v) in d { out[k] = Array(v.keys) } }
        return out
    }

    // MARK: Containers

    func containers(method: String, seg: [String], req: FakeHTTPRequest, conn: FakeConnection, head: Bool) -> Bool {
        if seg.count == 2, seg[1] == "json", method == "GET" {
            let all = req.flag("all")
            let f = filters(req)
            var list = world.locked { world.containers }
            list = list.filter { c in
                if !all && c.state != "running" { return false }
                if let s = f["status"], !s.contains(c.state) { return false }
                if let n = f["name"], !n.contains(where: { c.name.contains($0) }) { return false }
                if let i = f["id"], !i.contains(where: { c.id.hasPrefix($0) }) { return false }
                if let l = f["label"] {
                    for want in l {
                        let kv = want.split(separator: "=", maxSplits: 1).map(String.init)
                        guard let v = c.labels[kv[0]] else { return false }
                        if kv.count == 2, v != kv[1] { return false }
                    }
                }
                return true
            }
            list.sort { ($0.created, $1.name) > ($1.created, $0.name) }
            if let limit = req.query["limit"].flatMap(Int.init), limit > 0 { list = Array(list.prefix(limit)) }
            let json = world.locked { list.map { world.containerSummary($0) } }
            conn.respondJSON(200, json)
            return true
        }
        if seg.count == 2, seg[1] == "prune", method == "POST" {
            let r = world.pruneContainers()
            conn.respondJSON(200, ["ContainersDeleted": r.deleted, "SpaceReclaimed": r.reclaimed])
            return true
        }
        if seg.count == 2, seg[1] == "create", method == "POST" {
            switch world.create(name: req.query["name"], body: FakeJSON.parse(req.body), platform: req.query["platform"]) {
            case .ok(let r): conn.respondJSON(201, ["Id": r.id, "Warnings": r.warnings])
            case .fail(let s, let m): conn.respondError(s, m)
            }
            return true
        }
        guard seg.count >= 2 else { conn.respondError(404, "page not found"); return true }
        let ref = seg[1]
        let action = seg.count > 2 ? seg[2] : ""

        if seg.count == 2, method == "DELETE" {
            reply(world.remove(ref, force: req.flag("force")), conn)
            return true
        }
        guard let c = world.container(ref) else {
            conn.respondError(404, "No such container: \(ref)")
            return true
        }
        switch (method, action) {
        case ("GET", "json"):
            conn.respondJSON(200, world.locked { world.containerInspect(c) }, head: head)
        case ("POST", "start"): reply304(world.start(ref), conn)
        case ("POST", "stop"): reply304(world.stop(ref), conn); world.reapAutoRemoved()
        case ("POST", "restart"): reply(world.restart(ref), conn)
        case ("POST", "pause"): reply(world.pause(ref), conn)
        case ("POST", "unpause"): reply(world.unpause(ref), conn)
        case ("POST", "kill"): reply(world.kill(ref, signal: req.query["signal"] ?? "SIGKILL"), conn); world.reapAutoRemoved()
        case ("GET", "logs"): logs(c, req, conn); return false
        case ("GET", "stats"): stats(c, req, conn); return false
        case ("POST", "exec"):
            let body = FakeJSON.parse(req.body)
            let cmd = body["Cmd"] as? [String] ?? []
            if cmd.isEmpty { conn.respondError(400, "No exec command specified"); break }
            switch world.createExec(container: ref, cmd: cmd, tty: body["Tty"] as? Bool ?? false) {
            case .ok(let id): conn.respondJSON(201, ["Id": id])
            case .fail(let s, let m): conn.respondError(s, m)
            }
        case (_, "archive"): archive(c, method: req.method, req: req, conn: conn)
        default: conn.respondError(404, "page not found")
        }
        return true
    }

    func reply(_ r: FakeResult<Bool>, _ conn: FakeConnection) {
        switch r {
        case .ok: conn.respond(204)
        case .fail(let s, let m): conn.respondError(s, m)
        }
    }

    func reply304(_ r: FakeResult<Bool>, _ conn: FakeConnection) {
        switch r {
        case .ok(let changed): conn.respond(changed ? 204 : 304)
        case .fail(let s, let m): conn.respondError(s, m)
        }
    }

    // MARK: Logs

    func logs(_ c: FakeContainer, _ req: FakeHTTPRequest, _ conn: FakeConnection) {
        let follow = req.flag("follow")
        let wantOut = req.flag("stdout", default: false)
        let wantErr = req.flag("stderr", default: false)
        let timestamps = req.flag("timestamps")
        let since = req.query["since"].flatMap(Double.init) ?? 0
        let until = req.query["until"].flatMap(Double.init) ?? 0
        let tail = req.query["tail"].flatMap(Int.init)
        if !wantOut && !wantErr { conn.respondError(400, "Bad parameters: you must choose at least one stream"); return }
        let tty = c.tty
        conn.startChunked(contentType: tty ? "application/vnd.docker.raw-stream" : "application/vnd.docker.multiplexed-stream")

        func render(_ l: FakeLogLine) -> [UInt8] {
            let text = (timestamps ? FakeUtil.iso(l.date) + " " : "") + l.text + "\n"
            return tty ? Array(text.utf8) : frame(l.stream, text)
        }
        func accept(_ l: FakeLogLine) -> Bool {
            (l.stream == 1 ? wantOut : wantErr)
                && (since == 0 || l.date.timeIntervalSince1970 >= since)
                && (until == 0 || l.date.timeIntervalSince1970 <= until)
        }
        var sent = 0
        var lines = world.locked { world.containerIndex(c.id).map { world.containers[$0].logs } ?? [] }
        sent = lines.count
        var first = lines.filter(accept)
        if let tail, tail >= 0 { first = Array(first.suffix(tail)) }
        for l in first { if !conn.chunk(render(l)) { return } }
        if follow {
            while !world.isShutdown {
                if conn.peerClosed(waitingMs: 0) { return }
                let (fresh, running): ([FakeLogLine], Bool) = {
                    world.cond.lock(); defer { world.cond.unlock() }
                    func snapshot() -> ([FakeLogLine], Bool) {
                        guard let i = world.containerIndex(c.id) else { return ([], false) }
                        return (Array(world.containers[i].logs.dropFirst(sent)), world.containers[i].state == "running")
                    }
                    var s = snapshot()
                    if s.0.isEmpty && s.1 && !world.shutdown { world.cond.wait(until: Date().addingTimeInterval(0.3)); s = snapshot() }
                    return s
                }()
                sent += fresh.count
                for l in fresh where accept(l) { if !conn.chunk(render(l)) { return } }
                if !running && fresh.isEmpty { break }
            }
        }
        lines = []
        conn.endChunked()
    }

    // MARK: Stats

    func stats(_ c: FakeContainer, _ req: FakeHTTPRequest, _ conn: FakeConnection) {
        let stream = req.flag("stream", default: true)
        if !stream || req.flag("one-shot") {
            let sample = world.statsSample(c.id) ?? [:]
            conn.respondJSON(200, sample)
            return
        }
        conn.startChunked(contentType: "application/json")
        while !world.isShutdown {
            world.locked { world.statsTick += 1 }
            guard let sample = world.statsSample(c.id) else { break }
            var bytes = [UInt8](FakeJSON.data(sample))
            bytes.append(10)
            if !conn.chunk(bytes) { return }
            if conn.peerClosed(waitingMs: ms(tickInterval)) { return }
        }
        conn.endChunked()
    }

    // MARK: Archive

    func archive(_ c: FakeContainer, method: String, req: FakeHTTPRequest, conn: FakeConnection) {
        let p = req.query["path"] ?? "/"
        var norm = FakeTree.normalize(p)
        // PUT into a volume's mount (Import from File… through a helper container): the volume grows by the archive's size.
        // PUT at / whose entries sit under a volume mount (`volume/<files>`, Migrate's copy of a volume): each mount gets its part.
        if method == "PUT", norm == "/", FakeTar.isArchive(req.body), c.mounts.contains(where: { $0.type == "volume" }) {
            let files = FakeTar.read(req.body)
            for mount in c.mounts where mount.type == "volume" {
                guard let volume = mount.name else { continue }
                let prefix = String(FakeTree.normalize(mount.destination).dropFirst()) + "/"
                let inside = files.filter { $0.key.hasPrefix(prefix) && !$0.key.hasSuffix("/") && $0.key.count > prefix.count }
                world.putFiles(volume, Dictionary(uniqueKeysWithValues: inside.map { (String($0.key.dropFirst(prefix.count)), $0.value) }), size: Int64(req.body.count))
            }
            conn.respond(200, contentType: "text/plain", body: Data())
            return
        }
        if method == "GET", let fail = world.failName, c.mounts.contains(where: { $0.type == "volume" && $0.name == fail }) {
            conn.respondError(500, "archive/tar: write too long")
            return
        }
        if method == "PUT", let mount = c.mounts.first(where: { $0.type == "volume" && FakeTree.normalize($0.destination) == norm }), let volume = mount.name {
            guard FakeTar.isArchive(req.body) else {
                conn.respondError(400, "Error processing tar file(exit status 1): unexpected EOF")
                return
            }
            world.putArchive(volume, req.body)
            conn.respond(200, contentType: "text/plain", body: Data())
            return
        }
        // As the engine: a symbolic link is archived as the link itself, unless the path ends in `/.` (or `/`), which follows it.
        let followsLink = p.hasSuffix("/.") || (p.hasSuffix("/") && p.count > 1)
        let linkTarget = FakeTree.links[norm] ?? ""
        if followsLink, let resolved = FakeTree.resolve(link: norm) { norm = resolved }
        guard let entries = FakeTree.entries(path: norm, container: c) else {
            conn.respondError(404, "Could not find the file \(p) in container \(c.id)")
            return
        }
        let isDir = FakeTree.directories(for: c).contains(norm)
        let isLink = !followsLink && !linkTarget.isEmpty
        let size = isDir ? 4096 : isLink ? linkTarget.count : entries[0].content.count
        let stat: [String: Any] = ["name": norm == "/" ? "/" : String(norm.split(separator: "/").last!), "size": size, "mode": isLink ? 134218239 : isDir ? 2147484141 : 420, "mtime": FakeUtil.iso(c.created).replacingOccurrences(of: ".000000000Z", with: "Z"), "linkTarget": isLink ? linkTarget : ""]
        let statHeader = FakeJSON.data(stat).base64EncodedString()
        switch method {
        case "HEAD":
            conn.respond(200, contentType: "application/x-tar", headers: [("X-Docker-Container-Path-Stat", statHeader)], head: true)
        case "GET":
            conn.respond(200, contentType: "application/x-tar", body: Data(FakeTar.archive(entries)), headers: [("X-Docker-Container-Path-Stat", statHeader)])
        case "PUT":
            conn.respond(200, contentType: "text/plain", body: Data())
        default:
            conn.respondError(404, "page not found")
        }
    }

    // MARK: Exec

    func execRoutes(method: String, seg: [String], req: FakeHTTPRequest, conn: FakeConnection) -> Bool {
        guard seg.count == 3 else { conn.respondError(404, "page not found"); return true }
        guard let exec = world.exec(seg[1]) else { conn.respondError(404, "No such exec instance: \(seg[1])"); return true }
        switch (method, seg[2]) {
        case ("POST", "start"):
            let body = FakeJSON.parse(req.body)
            let detach = body["Detach"] as? Bool ?? false
            guard let container = world.container(exec.containerID) else { conn.respondError(404, "No such container: \(exec.containerID)"); return true }
            world.updateExec(exec.id) { $0.running = true; if let tty = body["Tty"] as? Bool { $0.tty = tty } }
            world.locked { world.emit("container", "exec_start: " + exec.cmd.joined(separator: " "), id: container.id, from: container.image, attributes: world.containerAttributes(container)) }
            let current = world.exec(exec.id) ?? exec
            if detach {
                var shell = FakeShell(container: container)
                let o = shell.run(exec.cmd.joined(separator: " "))
                world.updateExec(exec.id) { $0.running = false; $0.exitCode = o.exit ?? shell.lastExit }
                conn.respond(200, contentType: "application/vnd.docker.raw-stream")
                return true
            }
            conn.hijack(contentType: current.tty ? "application/vnd.docker.raw-stream" : "application/vnd.docker.multiplexed-stream")
            serveExec(current, container: container, conn: conn)
            return false
        case ("POST", "resize"):
            let h = req.query["h"].flatMap(Int.init) ?? 24
            let w = req.query["w"].flatMap(Int.init) ?? 80
            world.updateExec(exec.id) { $0.height = h; $0.width = w }
            conn.respond(200, contentType: "text/plain")
        case ("GET", "json"):
            conn.respondJSON(200, [
                "ID": exec.id, "Running": exec.running, "ExitCode": exec.exitCode.map { $0 as Any } ?? NSNull(),
                "ProcessConfig": ["tty": exec.tty, "entrypoint": exec.cmd.first ?? "", "arguments": Array(exec.cmd.dropFirst()), "privileged": false, "user": ""] as [String: Any],
                "OpenStdin": true, "OpenStderr": true, "OpenStdout": true, "CanRemove": !exec.running,
                "ContainerID": exec.containerID, "DetachKeys": "", "Pid": exec.running ? 4321 : 0,
            ])
        default: conn.respondError(404, "page not found")
        }
        return true
    }

    // MARK: Images

    func images(method: String, seg: [String], req: FakeHTTPRequest, conn: FakeConnection) -> Bool {
        if seg.count == 2, seg[1] == "json", method == "GET" {
            let all = req.flag("all")
            let f = filters(req)
            let used = Set(world.locked { world.containers.map(\.imageID) })
            var list = world.locked { world.images }
            list = list.filter { img in
                if !all && img.tags.isEmpty && !used.contains(img.id) && false { return false }
                if let d = f["dangling"] { let want = d.contains("true"); if (img.tags.isEmpty) != want { return false } }
                if let r = f["reference"], !r.contains(where: { pat in img.tags.contains { $0.hasPrefix(pat) || $0 == pat } }) { return false }
                return true
            }
            conn.respondJSON(200, world.locked { list.map { world.imageSummary($0) } })
            return true
        }
        if seg.count == 2, seg[1] == "create", method == "POST" {
            pull(req, conn)
            return false
        }
        if seg.count == 2, seg[1] == "load", method == "POST" {
            // As the engine: the answer is a JSON stream with a 200 status; a body that is not an image archive says so inside it.
            guard let tags = FakeTar.manifestTags(req.body) else {
                conn.respond(200, contentType: "application/json", body: Data(#"{"errorDetail":{"message":"unexpected EOF"},"error":"unexpected EOF"}"#.utf8 + [10]))
                return true
            }
            let saved = FakeTar.manifestFacts(req.body)
            let names = world.loadImages(tags: tags, size: saved.size ?? Int64(req.body.count), arch: saved.arch)
            let lines = names.map { name in FakeJSON.data(["stream": (name.hasPrefix("sha256:") ? "Loaded image ID: " : "Loaded image: ") + name + "\n"]) + Data([10]) }
            conn.respond(200, contentType: "application/json", body: lines.reduce(Data(), +))
            return true
        }
        if seg.count == 2, seg[1] == "prune", method == "POST" {
            let dangling = filters(req)["dangling"].map { $0.contains("true") || $0.contains("1") } ?? true
            let r = world.pruneImages(dangling: dangling)
            conn.respondJSON(200, ["ImagesDeleted": r.deleted.isEmpty ? NSNull() : r.deleted as Any, "SpaceReclaimed": r.reclaimed])
            return true
        }
        if seg.count == 2, seg[1] == "search", method == "GET" {
            let term = req.query["term"] ?? ""
            let limit = req.query["limit"].flatMap(Int.init) ?? 25
            let names = ["nginx", "postgres", "redis", "node", "python", "mysql", "alpine", "busybox", "traefik", "grafana/grafana"]
            let hits = names.filter { $0.contains(term) }.prefix(limit)
            conn.respondJSON(200, hits.enumerated().map { i, n in
                ["name": n, "description": "Fake \(n) image", "is_official": !n.contains("/"), "is_automated": false, "star_count": 10_000 - i * 700] as [String: Any]
            })
            return true
        }
        // /images/{name...}/get: `docker save` of one image, a tar with manifest.json (its tags, its size for the loader) and a layer of
        // a thousandth of its size (Migrate from Docker Desktop streams it into the other engine's /images/load).
        if method == "GET", seg.last == "get", seg.count >= 3 {
            let name = seg[1..<(seg.count - 1)].joined(separator: "/")
            guard let image = world.locked({ world.imageIndex(name).map { world.images[$0] } }) else {
                conn.respondError(404, "reference does not exist")
                return true
            }
            if let fail = world.failName, image.tags.contains(fail) || name == fail {
                conn.respondError(500, "write /var/lib/docker/tmp/docker-export: input/output error")
                return true
            }
            let config = image.id.replacingOccurrences(of: "sha256:", with: "")
            let manifest: [[String: Any]] = [["Config": "blobs/sha256/\(config)", "RepoTags": image.tags, "Layers": ["blobs/sha256/layer"], "FakeSize": image.size,
                                              "FakeArch": image.arch ?? "arm64"]]
            let layer = [UInt8](repeating: 0x2e, count: Int(min(max(image.size / 1000, 4096), 8 << 20)))
            let now = world.now()
            let tar = FakeTar.archive([
                FakeTar.Entry(path: "manifest.json", isDirectory: false, content: Array(FakeJSON.data(manifest)), mode: 0o644, mtime: now),
                FakeTar.Entry(path: "blobs/sha256/layer", isDirectory: false, content: layer, mode: 0o644, mtime: now),
            ])
            conn.respond(200, contentType: "application/x-tar", body: Data(tar))
            return true
        }
        // /images/{name...}/json and DELETE /images/{name...}; names may contain slashes.
        if method == "GET", seg.last == "json", seg.count >= 3 {
            let name = seg[1..<(seg.count - 1)].joined(separator: "/")
            switch world.locked({ world.imageIndex(name).map { world.imageInspect(world.images[$0]) } }) {
            case .some(let j): conn.respondJSON(200, j)
            case .none: conn.respondError(404, "No such image: \(name)")
            }
            return true
        }
        if method == "DELETE", seg.count >= 2 {
            let name = seg[1...].joined(separator: "/")
            switch world.removeImage(name, force: req.flag("force")) {
            case .ok(let r): conn.respondJSON(200, r)
            case .fail(let s, let m): conn.respondError(s, m)
            }
            return true
        }
        conn.respondError(404, "page not found")
        return true
    }

    func pull(_ req: FakeHTTPRequest, _ conn: FakeConnection) {
        let from = req.query["fromImage"] ?? ""
        var tag = req.query["tag"] ?? ""
        var repo = from
        if let at = from.firstIndex(of: "@") { tag = String(from[from.index(after: at)...]); repo = String(from[..<at]) }
        else if tag.isEmpty, let colon = from.lastIndex(of: ":"), !from[colon...].contains("/") { repo = String(from[..<colon]); tag = String(from[from.index(after: colon)...]) }
        if tag.isEmpty { tag = "latest" }
        let ref = "\(repo):\(tag)"
        guard case .ok(let plan) = world.pullImage(reference: ref) else {
            if case .fail(let s, let m) = world.pullImage(reference: ref) { conn.respondError(s, m) }
            return
        }
        conn.startChunked(contentType: "application/json")
        let official = repo.contains("/") ? repo : "library/" + repo
        func line(_ d: [String: Any]) -> Bool { conn.chunk([UInt8](FakeJSON.data(d)) + [13, 10]) }
        guard line(["status": "Pulling from \(official)", "id": tag]) else { return }
        for l in plan.layers { guard line(["status": "Pulling fs layer", "progressDetail": [String: Int](), "id": l]) else { return } }
        let total = 12_000_000
        for step in 1...4 {
            for l in plan.layers {
                let cur = total * step / 4
                let bar = String(repeating: "=", count: step * 5) + ">" + String(repeating: " ", count: 20 - step * 5)
                guard line(["status": "Downloading", "progressDetail": ["current": cur, "total": total], "progress": "[\(bar)]  \(cur / 1000)kB/\(total / 1000)kB", "id": l]) else { return }
            }
            if conn.peerClosed(waitingMs: ms(tickInterval / 5)) { return }
            if ref.contains("flaky"), step == 2 {
                _ = line(["errorDetail": ["message": "unexpected EOF"], "error": "unexpected EOF"])
                conn.endChunked()
                return
            }
        }
        for l in plan.layers {
            _ = line(["status": "Verifying Checksum", "progressDetail": [String: Int](), "id": l])
            _ = line(["status": "Download complete", "progressDetail": [String: Int](), "id": l])
            _ = line(["status": "Extracting", "progressDetail": ["current": total, "total": total], "progress": "[==================================================>]  \(total / 1000)kB/\(total / 1000)kB", "id": l])
            _ = line(["status": "Pull complete", "progressDetail": [String: Int](), "id": l])
        }
        world.finishPull(reference: ref, digest: plan.digest)
        _ = line(["status": "Digest: \(plan.digest)"])
        _ = line(["status": plan.existed ? "Status: Image is up to date for \(ref)" : "Status: Downloaded newer image for \(ref)"])
        conn.endChunked()
    }

    // MARK: Volumes

    func volumes(method: String, seg: [String], req: FakeHTTPRequest, conn: FakeConnection) -> Bool {
        switch (method, seg.count, seg.count > 1 ? seg[1] : "") {
        case ("GET", 1, _):
            let f = filters(req)
            var list = world.locked { world.volumes }
            if let d = f["dangling"] { let want = d.contains("true") || d.contains("1"); list = list.filter { v in (world.locked { world.volumeRefCount(v.name) } == 0) == want } }
            if let l = f["label"] { list = list.filter { v in l.allSatisfy { v.labels[String($0.split(separator: "=")[0])] != nil } } }
            conn.respondJSON(200, ["Volumes": world.locked { list.map { world.volumeJSON($0) } }, "Warnings": NSNull()])
        case ("POST", 2, "create"):
            let b = FakeJSON.parse(req.body)
            let name = (b["Name"] as? String).flatMap { $0.isEmpty ? nil : $0 }
            if case .ok(let v) = world.createVolume(name: name, labels: b["Labels"] as? [String: String] ?? [:]) {
                conn.respondJSON(201, world.locked { world.volumeJSON(v) })
            }
        case ("POST", 2, "prune"):
            let f = filters(req)
            let r = world.pruneVolumes(all: f["all"]?.contains("true") ?? false)
            conn.respondJSON(200, ["VolumesDeleted": r.deleted.isEmpty ? NSNull() : r.deleted as Any, "SpaceReclaimed": r.reclaimed])
        case ("GET", 2, let name):
            if let v = world.locked({ world.volumes.first { $0.name == name } }) { conn.respondJSON(200, world.locked { world.volumeJSON(v, usage: true) }) }
            else { conn.respondError(404, "get \(name): no such volume") }
        case ("DELETE", 2, let name): reply(world.removeVolume(name, force: req.flag("force")), conn)
        default: conn.respondError(404, "page not found")
        }
        return true
    }

    // MARK: Networks

    func networks(method: String, seg: [String], req: FakeHTTPRequest, conn: FakeConnection) -> Bool {
        switch (method, seg.count, seg.count > 1 ? seg[1] : "") {
        case ("GET", 1, _):
            conn.respondJSON(200, world.locked { world.networks.map { world.networkJSON($0) } })
        case ("POST", 2, "create"):
            let b = FakeJSON.parse(req.body)
            guard let name = b["Name"] as? String, !name.isEmpty else { conn.respondError(400, "network name is required"); break }
            let subnet = ((b["IPAM"] as? [String: Any])?["Config"] as? [[String: Any]])?.first?["Subnet"] as? String
            switch world.createNetwork(name: name, driver: b["Driver"] as? String ?? "bridge", labels: b["Labels"] as? [String: String] ?? [:],
                                       ipv6: b["EnableIPv6"] as? Bool ?? false, subnet: subnet.flatMap { $0.isEmpty ? nil : $0 }) {
            case .ok(let n): conn.respondJSON(201, ["Id": n.id, "Warning": ""])
            case .fail(let s, let m): conn.respondError(s, m)
            }
        case ("POST", 2, "prune"):
            let r = world.pruneNetworks()
            conn.respondJSON(200, ["NetworksDeleted": r.isEmpty ? NSNull() : r as Any])
        case ("GET", 2, let ref):
            if let n = world.locked({ world.networkIndex(ref).map { world.networks[$0] } }) { conn.respondJSON(200, world.locked { world.networkJSON(n) }) }
            else { conn.respondError(404, "network \(ref) not found") }
        case ("DELETE", 2, let ref): reply(world.removeNetwork(ref), conn)
        default: conn.respondError(404, "page not found")
        }
        return true
    }

    // MARK: Events

    func events(_ req: FakeHTTPRequest, _ conn: FakeConnection) {
        let f = filters(req)
        let since = req.query["since"].flatMap(Double.init)
        let until = req.query["until"].flatMap(Double.init)
        conn.startChunked(contentType: "application/json", headers: [("Api-Version", world.apiVersion)])
        var index = world.locked { since == nil ? world.events.count : (world.events.firstIndex { $0.time.timeIntervalSince1970 >= since! } ?? world.events.count) }
        while !world.isShutdown {
            if conn.peerClosed(waitingMs: 0) { return }
            let fresh: [FakeEvent] = {
                world.cond.lock(); defer { world.cond.unlock() }
                if world.events.count <= index && !world.shutdown { world.cond.wait(until: Date().addingTimeInterval(0.3)) }
                let out = Array(world.events.dropFirst(index))
                index += out.count
                return out
            }()
            for e in fresh {
                if let t = f["type"], !t.contains(e.type) { continue }
                if let a = f["event"], !a.contains(e.action) { continue }
                if let c = f["container"], !c.contains(where: { e.attributes["name"] == $0 || e.id.hasPrefix($0) }) { continue }
                if let u = until, e.time.timeIntervalSince1970 > u { conn.endChunked(); return }
                let bytes = world.locked { [UInt8](FakeJSON.data(world.eventJSON(e))) } + [10]
                if !conn.chunk(bytes) { return }
            }
            if let u = until, Date().timeIntervalSince1970 > u { break }
        }
        conn.endChunked()
    }
}

/// A running fake engine: world, handler and socket server.
public final class FakeDockerServer: @unchecked Sendable {
    public let world: FakeWorld
    public let handler: FakeDockerHandler
    private let server: FakeUnixHTTPServer
    private var ticker: Thread?
    private var running = false
    public let socketPath: String

    public init(socketPath: String, world: FakeWorld, tickInterval: TimeInterval = 1.0, runTicker: Bool = true) {
        self.socketPath = socketPath
        self.world = world
        let handler = FakeDockerHandler(world: world)
        handler.tickInterval = tickInterval
        self.handler = handler
        self.runTicker = runTicker
        server = FakeUnixHTTPServer(socketPath: socketPath, serverHeaders: [
            ("Api-Version", world.apiVersion), ("Docker-Experimental", "false"), ("Ostype", "linux"),
            ("Server", "Docker/\(world.serverVersion) (linux)"),
        ], handler: { handler.handle($0, $1) })
    }

    private let runTicker: Bool

    /// FAKE_DOCKER_WARMUP: for this many seconds after start every connection is closed unanswered (Docker not answering yet).
    public func warm(for seconds: TimeInterval) { server.warmUntil = Date().addingTimeInterval(seconds) }

    public func start() throws {
        try server.start()
        running = true
        if runTicker {
            let interval = handler.tickInterval
            let t = Thread { [weak self] in
                while let self, self.running {
                    Thread.sleep(forTimeInterval: interval)
                    self.world.tickLogs()
                }
            }
            t.name = "fake-dockerd-ticker"
            t.start()
            ticker = t
        }
    }

    /// True while a client is connected or spoke within `seconds`.
    public func isActive(within seconds: TimeInterval) -> Bool { server.isActive(within: seconds) }

    public func stop() {
        running = false
        world.stopStreams()
        server.stop()
    }
}
