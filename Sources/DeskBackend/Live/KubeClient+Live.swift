import DeskKit
import Foundation

extension KubeClient {
    /// The live KubeClient: kubectl on the machine's context (`colima` or `colima-<name>`); the backend keeps the running port forwards.
    public static func live(backend: Backend) -> Self {
        KubeClient(
            namespaces: { machine in
                let target = try await backend.kubeTarget(machine)
                return try await deskErrors { try await target.port.namespaces(context: target.context) }
            },
            pods: { machine, namespace in
                let target = try await backend.kubeTarget(machine)
                let pods = try await deskErrors { try await target.port.pods(context: target.context, namespace: namespace) }
                if namespace == nil { await backend.store.setPods(pods, of: machine) }
                return pods
            },
            services: { machine, namespace in
                let target = try await backend.kubeTarget(machine)
                return try await deskErrors { try await target.port.services(context: target.context, namespace: namespace) }
            },
            logs: { machine, namespace, pod, container in
                relay {
                    let target = try await backend.kubeTarget(machine)
                    return target.port.logs(context: target.context, namespace: namespace, pod: pod, container: container)
                }
            },
            logsTail: { machine, namespace, pod, container, tail, previous in
                relay {
                    let target = try await backend.kubeTarget(machine)
                    return target.port.logs(context: target.context, namespace: namespace, pod: pod, container: container, tail: tail, previous: previous)
                }
            },
            delete: { machine, kind, namespace, name in
                let target = try await backend.kubeTarget(machine)
                try await deskErrors { try await target.port.delete(context: target.context, kind: kind, namespace: namespace, name: name) }
            },
            portForward: { machine, namespace, service, remotePort, localPort in
                let target = try await backend.kubeTarget(machine)
                var forward = try await deskErrors {
                    try await target.port.portForward(context: target.context, namespace: namespace, service: service, remotePort: remotePort, localPort: localPort)
                }
                forward.machine = machine
                await backend.addPortForward(forward)
                return forward
            },
            stopPortForward: { id in
                let port = try await backend.kubePort()
                try await deskErrors { try await port.stopPortForward(id) }
                await backend.removePortForward(id)
            },
            portForwards: { await backend.currentPortForwards() },
            portForwardFailure: { id in
                guard let port = try? await backend.kubePort() else { return nil }
                return await port.portForwardFailure(id)
            },
            stopAllPortForwards: { await backend.stopAllPortForwards() },
            exec: { machine, namespace, pod, container, size in
                let target = try await backend.kubeTarget(machine)
                return try await deskErrors { try await target.port.exec(context: target.context, namespace: namespace, pod: pod, container: container, size: size) }
            },
            top: { machine, namespace, pod in
                let target = try await backend.kubeTarget(machine)
                return try await deskErrors { try await target.port.top(context: target.context, namespace: namespace, pod: pod) }
            }
        )
    }
}
