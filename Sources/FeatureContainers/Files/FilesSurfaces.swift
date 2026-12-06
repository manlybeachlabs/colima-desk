import CastleDesign
import ComposableArchitecture
import DeskFiles
import DeskKit
import Foundation
import SwiftUI

/// Snapshot surfaces of the Files tab: every state. The Containers page list adds `FilesSurfaces.surfaces` to its own.
public enum FilesSurfaces {
    static func ago(_ seconds: Double) -> Date { Date().addingTimeInterval(-seconds) }

    static let root: [FileEntry] = [
        FileEntry(path: "/app", name: "app", kind: .directory, modified: ago(86_400), mode: "drwxr-xr-x"),
        FileEntry(path: "/bin", name: "bin", kind: .symlink, modified: ago(9_000_000), mode: "lrwxrwxrwx", linkTarget: "usr/bin"),
        FileEntry(path: "/etc", name: "etc", kind: .directory, modified: ago(7_200), mode: "drwxr-xr-x"),
        FileEntry(path: "/var", name: "var", kind: .directory, modified: ago(400_000), mode: "drwxr-xr-x"),
        FileEntry(path: "/entrypoint.sh", name: "entrypoint.sh", kind: .file, size: 1_204, modified: ago(86_400), mode: "-rwxr-xr-x"),
        FileEntry(path: "/hostname", name: "hostname", kind: .file, size: 13, modified: ago(7_200), mode: "-rw-r--r--"),
        FileEntry(path: "/core.dump", name: "core.dump", kind: .file, size: 48_000_000, modified: ago(3_600), mode: "-rw-------"),
    ]

    @MainActor
    static func surface(_ id: String, scenario: Scenario = .busy20, width: Double = 900, height: Double = 560, _ initial: @escaping @MainActor @Sendable () -> FilesFeature.State) -> SnapshotSurface {
        SnapshotSurface(id: "containers.files-\(id)", scenario: scenario, width: width, height: height) {
            AnyView(PaletteRoot { FilesView(store: Store(initialState: initial()) { FilesFeature() }) }.environment(\.isStaticRender, true))
        }
    }

    static func loaded(path: String = "/", _ entries: [FileEntry] = root) -> FilesFeature.State {
        var s = FilesFeature.State(machine: "default", containerID: "web", name: "web", path: path)
        s.listing = .loaded(entries)
        return s
    }

    public static let surfaces: [SnapshotSurface] = {
        let page = (1...60).map { FileEntry(path: "/data/part-\($0).csv", name: "part-\($0).csv", kind: .file, size: Int64($0 * 31_337), modified: ago(Double($0) * 3_000), mode: "-rw-r--r--") }
        let longNames = [
            FileEntry(path: "/x/a-directory-with-an-extremely-long-name-that-goes-on-and-on-and-on-and-on-and-on", name: "a-directory-with-an-extremely-long-name-that-goes-on-and-on-and-on-and-on-and-on", kind: .directory, modified: ago(100), mode: "drwxr-xr-x"),
            FileEntry(path: "/x/a-file-with-an-extremely-long-name-that-goes-on-and-on-and-on-and-on-and-on.tar.gz", name: "a-file-with-an-extremely-long-name-that-goes-on-and-on-and-on-and-on-and-on.tar.gz", kind: .file, size: 123_456_789, modified: ago(200_000), mode: "-rw-r--r--"),
            FileEntry(path: "/x/lib64", name: "lib64", kind: .symlink, modified: ago(5_000_000), mode: "lrwxrwxrwx", linkTarget: "/usr/lib/x86_64-linux-gnu/some/very/deep/folder/that/is/long"),
        ]
        return MainActor.assumeIsolated { [
            surface("loading") { var s = FilesFeature.State(machine: "default", containerID: "web", name: "web"); s.listing = .loading; return s },
            surface("list") { loaded() },
            surface("folder") { loaded(path: "/etc", [FileEntry(path: "/etc/hostname", name: "hostname", kind: .file, size: 13, modified: ago(7_200), mode: "-rw-r--r--"), FileEntry(path: "/etc/os-release", name: "os-release", kind: .file, size: 94, modified: ago(604_800), mode: "-rw-r--r--")]) },
            surface("preview-text") {
                var s = loaded(); s.selection = "/hostname"
                s.preview = .text("fake-container\n# a second line\nPORT=8080\nDEBUG=false\n", truncated: false); return s
            },
            surface("preview-truncated") {
                var s = loaded(); s.selection = "/entrypoint.sh"
                s.preview = .text("#!/bin/sh\nset -e\nexec \"$@\"\n", truncated: true); return s
            },
            surface("preview-binary") { var s = loaded(); s.selection = "/core.dump"; s.preview = .unavailable("Too big to preview (48 MB)"); return s },
            surface("preview-link") { var s = loaded(); s.selection = "/bin"; s.preview = .unavailable("This is a link to usr/bin"); return s },
            surface("empty") { loaded(path: "/var/log", []) },
            surface("error", scenario: .error) {
                var s = FilesFeature.State(machine: "default", containerID: "web", name: "web", path: "/root")
                s.listing = .failed(message: "No folder /root in the container", recovery: "Go up one folder or reload")
                return s
            },
            surface("long-names") { var s = loaded(path: "/x", longNames); s.selection = longNames[1].path; s.preview = .unavailable("Too big to preview (123.5 MB)"); return s },
            surface("many-rows", height: 700) { var s = loaded(path: "/data", page); s.sortColumn = .size; s.sortAscending = false; return s },
            surface("toast") { var s = loaded(); s.selection = "/hostname"; s.preview = .text("fake-container\n", truncated: false); s.toast = "Saved hostname to Downloads"; return s },
            surface("deep-path") { loaded(path: "/usr/local/lib/python3.12/site-packages/some_package/data", page) },
        ] }
    }()
}
