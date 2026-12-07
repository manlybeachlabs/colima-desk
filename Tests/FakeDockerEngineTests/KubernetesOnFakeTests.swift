import Foundation
import Testing

/// Owner review 2026-12-07: the fakes behave like Colima 0.10 and kubectl when Kubernetes is turned on and off, and on a service without a
/// selector (T3, T4, T5).
@Suite(.serialized) struct KubernetesOnFakeTests {
    /// fake-colima prints Colima's k3s lines the first time Kubernetes is turned on (downloading and installing, loading oci images,
    /// starting, updating config) and grows k3s in the private cache; turned on again, k3s is installed and only starts.
    @Test func CASE_COLIMA_39_fakeColimaPrintsTheK3sLinesOnce() {
        let cache = "/tmp/dkt-k3s-\(UUID().uuidString.prefix(8))"
        let env = FakeEnv(scenario: "busy-20", extra: ["DESK_COLIMA_CACHE_DIR": cache]); defer { env.cleanup(); try? FileManager.default.removeItem(atPath: cache) }
        #expect(env.colima("stop", "--profile", "default").code == 0)
        let on = env.colima("start", "--profile", "default", "--kubernetes=true")
        #expect(on.code == 0)
        let lines = on.err.split(separator: "\n").map(String.init)
        let k8s = lines.filter { $0.contains("context=kubernetes") }.map { $0.components(separatedBy: "msg=\"").last?.components(separatedBy: "\"").first ?? "" }
        #expect(k8s == ["provisioning ...", "downloading and installing ...", "loading oci images ...", "starting ...", "updating config ..."], "\(k8s)")
        #expect(!on.err.contains("downloading disk image"))
        let files = (try? FileManager.default.contentsOfDirectory(atPath: cache)) ?? []
        #expect(files.contains("fake-k3s-arm64") && files.contains("fake-k3s-airgap-images-arm64.tar.gz"), "\(files)")
        // Off: no k3s lines; on again: installed, only started.
        #expect(env.colima("stop", "--profile", "default").code == 0)
        let off = env.colima("start", "--profile", "default", "--kubernetes=false")
        #expect(off.code == 0 && !off.err.contains("context=kubernetes"))
        #expect(env.colima("stop", "--profile", "default").code == 0)
        let again = env.colima("start", "--profile", "default", "--kubernetes=true")
        #expect(again.err.contains("context=kubernetes") && !again.err.contains("downloading and installing"))
    }

    /// fake-kubectl refuses to forward a service without a selector with kubectl's own words (owner 4).
    @Test func CASE_K8S_49_fakeKubectlRefusesAServiceWithoutSelector() {
        let env = FakeEnv(scenario: "k8s-on"); defer { env.cleanup() }
        _ = env.colima("list")
        let r = env.kubectl("port-forward", "-n", "default", "service/kubernetes", "18443:443")
        #expect(r.code == 1)
        #expect(r.err.contains("error: cannot attach to *v1.Service: invalid service 'kubernetes': Service is defined without a selector"))
    }
}
