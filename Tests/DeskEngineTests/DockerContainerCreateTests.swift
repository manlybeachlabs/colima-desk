import DeskKit
import Foundation
import Testing
@testable import DeskEngine

/// containers-engine S30 to S36: New Container on the Engine API (golden request bodies, pull when missing, 409, exposed ports).
@Suite struct DockerContainerCreateTests {
    typealias Route = DockerContainersTests.Route

    static let filled = ContainerCreateSpec(
        image: "nginx:1.27", platform: "linux/amd64", name: "web", autoRemove: false, restartPolicy: "unless-stopped",
        ports: [.init(hostPort: 8080, containerPort: 80), .init(hostPort: 5353, containerPort: 53, proto: "udp")],
        env: ["A=1", "B=two words"], binds: [.init(source: "web-data", target: "/data"), .init(source: "/Users/me/site", target: "/srv", readOnly: true)],
        cmd: ["nginx", "-g", "daemon off;"], entrypoint: ["/docker-entrypoint.sh"], workingDir: "/srv", privileged: true)

    static func run(_ spec: ContainerCreateSpec, _ routes: [Route]) async throws -> ([ContainerCreateStep], ScriptedTransport) {
        let (docker, transport) = DockerContainersTests.containers(routes)
        var steps: [ContainerCreateStep] = []
        for try await step in docker.create(spec) { steps.append(step) }
        return (steps, transport)
    }

    static func body(_ transport: ScriptedTransport, _ prefix: String) -> [String: Any] {
        let request = transport.allRequests.first { $0.target.replacingOccurrences(of: "/v1.44", with: "").hasPrefix(prefix) }
        return (try? JSONSerialization.jsonObject(with: Data(request?.body ?? []))) as? [String: Any] ?? [:]
    }

    static let imageFound: Route = ("GET", "/images/", { _ in ScriptedReply(chunks: [Wire.json(#"{"Id":"sha256:1","Config":{"ExposedPorts":{"80/tcp":{},"443/tcp":{}}}}"#)]) })
    static let created: Route = ("POST", "/containers/create", { _ in ScriptedReply(chunks: [Wire.json(#"{"Id":"c0ffee","Warnings":[]}"#, status: 201)]) })

    @Test func S30_filledFormSendsEveryField() async throws {
        let (steps, transport) = try await Self.run(Self.filled, [Self.imageFound, Self.created])
        #expect(steps == [.creating, .created(id: "c0ffee")])
        #expect(DockerContainersTests.calls(transport) == ["GET /images/nginx:1.27/json", "POST /containers/create?name=web&platform=linux/amd64"])
        let body = Self.body(transport, "/containers/create")
        #expect(body["Image"] as? String == "nginx:1.27")
        #expect(body["Env"] as? [String] == ["A=1", "B=two words"])
        #expect(body["Cmd"] as? [String] == ["nginx", "-g", "daemon off;"])
        #expect(body["Entrypoint"] as? [String] == ["/docker-entrypoint.sh"])
        #expect(body["WorkingDir"] as? String == "/srv")
        #expect((body["ExposedPorts"] as? [String: Any]).map { Set($0.keys) } == ["80/tcp", "53/udp"])
        let host = body["HostConfig"] as? [String: Any] ?? [:]
        #expect(host["AutoRemove"] as? Bool == false)
        #expect(host["Privileged"] as? Bool == true)
        #expect((host["RestartPolicy"] as? [String: Any])?["Name"] as? String == "unless-stopped")
        #expect(host["Binds"] as? [String] == ["web-data:/data", "/Users/me/site:/srv:ro"])
        let bindings = host["PortBindings"] as? [String: [[String: String]]] ?? [:]
        #expect(bindings == ["80/tcp": [["HostPort": "8080"]], "53/udp": [["HostPort": "5353"]]])
    }

    @Test func S31_emptyFormSendsOnlyTheImage() async throws {
        let (_, transport) = try await Self.run(ContainerCreateSpec(image: "alpine"), [Self.imageFound, Self.created])
        #expect(DockerContainersTests.calls(transport).last == "POST /containers/create")
        let body = Self.body(transport, "/containers/create")
        #expect(Set(body.keys) == ["Image", "HostConfig"])
        let host = body["HostConfig"] as? [String: Any] ?? [:]
        #expect(Set(host.keys) == ["AutoRemove", "RestartPolicy", "Privileged"])
    }

    @Test func S32_removeAfterStopWinsOverRestartPolicy() async throws {
        var spec = ContainerCreateSpec(image: "alpine", autoRemove: true, restartPolicy: "always")
        spec.name = nil
        let (_, transport) = try await Self.run(spec, [Self.imageFound, Self.created])
        let host = Self.body(transport, "/containers/create")["HostConfig"] as? [String: Any] ?? [:]
        #expect(host["AutoRemove"] as? Bool == true)
        #expect((host["RestartPolicy"] as? [String: Any])?["Name"] as? String == "no")
    }

    @Test func S33_missingImageIsPulledWithThePlatformFirst() async throws {
        let pullLines = [#"{"status":"Pulling from library/postgres","id":"17"}"#, #"{"status":"Downloading","id":"a1","progressDetail":{"current":34,"total":120}}"#,
                         #"{"status":"Status: Downloaded newer image for postgres:17"}"#].map { Array(($0 + "\r\n").utf8) }
        let routes: [Route] = [
            ("GET", "/images/", { _ in ScriptedReply(chunks: [Wire.json(#"{"message":"No such image: postgres:17"}"#, status: 404)]) }),
            ("POST", "/images/create", { _ in ScriptedReply(chunks: [Wire.chunked(pullLines)]) }),
            Self.created,
        ]
        let (steps, transport) = try await Self.run(ContainerCreateSpec(image: "postgres:17", platform: "linux/arm64"), routes)
        #expect(DockerContainersTests.calls(transport) == ["GET /images/postgres:17/json", "POST /images/create?fromImage=postgres&tag=17&platform=linux/arm64",
                                                          "POST /containers/create?platform=linux/arm64"])
        #expect(steps.first == .pulling(PullProgress(status: "Pulling from library/postgres")))
        #expect(steps.contains(.pulling(PullProgress(layer: "a1", status: "Downloading", currentBytes: 34, totalBytes: 120))))
        #expect(steps.suffix(2) == [.creating, .created(id: "c0ffee")])
    }

    @Test func S34_takenNameIsInUse() async throws {
        let routes: [Route] = [Self.imageFound,
                               ("POST", "/containers/create", { _ in ScriptedReply(chunks: [Wire.json(#"{"message":"Conflict. The container name \"/web\" is already in use by container \"abc\"."}"#, status: 409)]) })]
        let error = await #expect(throws: DeskError.self) { _ = try await Self.run(ContainerCreateSpec(image: "nginx", name: "web"), routes) }
        #expect(error?.code == .inUse)
        #expect(error?.message == "A container named web already exists")
    }

    @Test func S35_unknownImageIsImageNotFound() async throws {
        let routes: [Route] = [
            ("GET", "/images/", { _ in ScriptedReply(chunks: [Wire.json(#"{"message":"No such image: acme/nope:latest"}"#, status: 404)]) }),
            ("POST", "/images/create", { _ in ScriptedReply(chunks: [Wire.json(#"{"message":"pull access denied for acme/nope, repository does not exist"}"#, status: 404)]) }),
        ]
        let error = await #expect(throws: DeskError.self) { _ = try await Self.run(ContainerCreateSpec(image: "acme/nope"), routes) }
        #expect(error?.code == .imageNotFound)
    }

    @Test func S36_exposedPortsComeFromTheImage() async throws {
        let (docker, _) = DockerContainersTests.containers([Self.imageFound])
        #expect(try await docker.exposedPorts("nginx:1.27") == [.init(hostPort: 80, containerPort: 80), .init(hostPort: 443, containerPort: 443)])
        let (missing, _) = DockerContainersTests.containers([("GET", "/images/", { _ in ScriptedReply(chunks: [Wire.json(#"{"message":"No such image: x"}"#, status: 404)]) })])
        #expect(try await missing.exposedPorts("x") == [])
    }
}
