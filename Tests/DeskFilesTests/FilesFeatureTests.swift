import ComposableArchitecture
import DeskFakes
import DeskKit
import Foundation
import Testing
@testable import DeskFiles

private let now = Date(timeIntervalSince1970: 1_800_000_000)
private func file(_ path: String, size: Int64 = 10, age: Double = 0) -> FileEntry {
    FileEntry(path: path, name: (path as NSString).lastPathComponent, kind: .file, size: size, modified: now.addingTimeInterval(-age), mode: "-rw-r--r--")
}
private func dir(_ path: String) -> FileEntry {
    FileEntry(path: path, name: (path as NSString).lastPathComponent, kind: .directory, mode: "drwxr-xr-x")
}

private let rootEntries = [file("/zeta.txt", size: 5), dir("/var"), file("/alpha.txt", size: 6), dir("/etc")]

@MainActor @Suite(.serialized) struct FilesFeatureTests {
    func store(list: @escaping @Sendable (String) throws -> [FileEntry] = { _ in rootEntries },
               read: @escaping @Sendable (String) throws -> Data = { _ in Data("hello\n".utf8) },
               ids: LockIsolated<[String]>? = nil) -> TestStoreOf<FilesFeature> {
        TestStore(initialState: FilesFeature.State(machine: "default", containerID: "web")) { FilesFeature() } withDependencies: {
            $0.archiveClient.listing = { _, _, path in FileListing(entries: try list(path)) }
            $0.archiveClient.read = { _, _, path, _ in try read(path) }
            $0.continuousClock = ImmediateClock()
        }
    }

    @Test func S50_listingFromArchiveListingWithTruncatedNote() async {
        // The fake world through ArchiveClient.listing: a whole folder, no note.
        let world = World(scenario: .busy20, delay: .zero)
        let id = try! await ContainersClient.fake(world).list("default").first { $0.state.isRunning }!.id
        let archive = ArchiveClient.fake(world)
        let store = TestStore(initialState: FilesFeature.State(machine: "default", containerID: id)) { FilesFeature() } withDependencies: {
            $0.archiveClient = archive
            $0.continuousClock = ImmediateClock()
        }
        store.exhaustivity = .off
        await store.send(.onAppear)
        await store.receive(\.listed)
        #expect(store.state.entries.map(\.name).contains("etc"))
        #expect(store.state.listingTruncated == false)
        // The backend stopped the scan early: the entries it has show, with the note.
        store.dependencies.archiveClient.listing = { machine, id, path in
            FileListing(entries: try await archive.listing(machine, id, path).entries, truncated: true)
        }
        await store.send(.refresh)
        await store.receive(\.listed)
        #expect(store.state.listingTruncated)
        #expect(store.state.entries.isEmpty == false)
        #expect(FilesText.listingTruncated.contains("not shown"))
    }

    @Test func S50_topFolderFoldersFirst() async {
        let store = store()
        await store.send(.onAppear) { $0.listing = .loading }
        await store.receive(.listed(path: "/", rootEntries)) { $0.listing = .loaded(rootEntries) }
        #expect(store.state.entries.map(\.name) == ["etc", "var", "alpha.txt", "zeta.txt"])
        #expect(store.state.crumbs.map(\.name) == ["/"])
    }

    @Test func S51_folderOpensInPlace() async {
        let inner = [file("/etc/hostname")]
        let store = store { $0 == "/" ? rootEntries : inner }
        await store.send(.onAppear) { $0.listing = .loading }
        await store.receive(.listed(path: "/", rootEntries)) { $0.listing = .loaded(rootEntries) }
        // A folder opens in place: read the first time, its entries one level in under it.
        await store.send(.open("/etc"))
        await store.receive(.toggle("/etc")) { $0.expanded = ["/etc"]; $0.children["/etc"] = .loading }
        #expect(store.state.rows.first { $0.entry.path == "/etc" }?.folder == .loading)
        await store.receive(.childrenListed(folder: "/etc", inner)) { $0.children["/etc"] = .loaded(inner) }
        #expect(store.state.rows.map(\.entry.name) == ["etc", "hostname", "var", "alpha.txt", "zeta.txt"])
        #expect(store.state.rows.map(\.depth) == [0, 1, 0, 0, 0])
        #expect(store.state.path == "/")
        // Selecting inside, then closing the folder: the selection goes with it; opening again reads nothing.
        await store.send(.select("/etc/hostname")) { $0.selection = "/etc/hostname"; $0.preview = .loading }
        // (the file says 10 bytes, 6 came: the preview says only the start shows)
        await store.receive(.previewLoaded(path: "/etc/hostname", Data("hello\n".utf8))) { $0.preview = .text("hello\n", truncated: true) }
        await store.send(.toggle("/etc")) { $0.expanded = []; $0.selection = nil; $0.preview = .none }
        await store.send(.toggle("/etc")) { $0.expanded = ["/etc"] }
        // A link into another folder navigates there (the path line and Up lead back).
        await store.send(.navigate("/etc")) { $0.path = "/etc"; $0.listing = .loading; $0.expanded = []; $0.children = [:] }
        await store.receive(.listed(path: "/etc", inner)) { $0.listing = .loaded(inner) }
        #expect(store.state.crumbs.map(\.name) == ["/", "etc"])
        await store.send(.up)
        await store.receive(.navigate("/")) { $0.path = "/"; $0.listing = .loading }
        await store.receive(.listed(path: "/", rootEntries)) { $0.listing = .loaded(rootEntries) }
        #expect(FilesMath.parent(of: "/a/b/c") == "/a/b")
        #expect(FilesMath.crumbs("/a/b").map(\.path) == ["/", "/a", "/a/b"])
    }

    @Test func S62_datesAreAbsolute() {
        let utc = TimeZone(identifier: "UTC")!
        let date = Date(timeIntervalSince1970: 1_794_788_520)   // Nov 16, 2026 at 12:22 AM UTC
        // (the formatter puts a narrow no-break space before AM)
        #expect(FilesText.modified(date, now: date, timeZone: utc).replacingOccurrences(of: "\u{202F}", with: " ") == "Nov 16, 2026 at 12:22 AM")
        // A date ahead of now (a container's clock ahead of the Mac) is never "in 0 sec." or "in …".
        let ahead = FilesText.modified(date.addingTimeInterval(30), now: date, timeZone: utc)
        #expect(!ahead.hasPrefix("in ") && ahead.contains("2026"))
        #expect(FilesText.modified(nil) == "–")
        #expect(FilesText.kind(.directory) == "Folder" && FilesText.kind(.symlink) == "Symlink" && FilesText.kind(.file) == "File")
    }

    @Test func S63_openInTerminalAsksThePage() async {
        let store = store { $0 == "/" ? rootEntries : [file("/etc/hostname")] }
        await store.send(.onAppear) { $0.listing = .loading }
        await store.receive(.listed(path: "/", rootEntries)) { $0.listing = .loaded(rootEntries) }
        // Nothing selected: the folder shown; a file: its folder; a folder: itself.
        await store.send(.openInTerminal)
        await store.receive(.delegate(.openInTerminal("/")))
        await store.send(.select("/etc")) { $0.selection = "/etc"; $0.preview = .unavailable("This is a folder") }
        await store.send(.openInTerminal)
        await store.receive(.delegate(.openInTerminal("/etc")))
        await store.send(.select("/alpha.txt")) { $0.selection = "/alpha.txt"; $0.preview = .loading }
        await store.receive(.previewLoaded(path: "/alpha.txt", Data("hello\n".utf8))) { $0.preview = .text("hello\n", truncated: false) }
        await store.send(.openInTerminal)
        await store.receive(.delegate(.openInTerminal("/")))
    }

    @Test func S64_fakeWorldServesScratchAndHelperTrees() async throws {
        let world = World(scenario: .busy20, delay: .zero)
        let archive = ArchiveClient.fake(world)
        let image = try await archive.listing("default", "scratch-abc", "/").entries.map(\.name)
        #expect(image.contains("etc"))
        let volume = try await archive.listing("default", "helper-abc", "/volume").entries.map(\.name)
        #expect(volume.contains("README.txt") && volume.contains("data"))
        let readme = try await archive.read("default", "helper-abc", "/volume/README.txt", 1024)
        #expect(!readme.isEmpty)
    }

    @Test func S52_sorting() async {
        let entries = [file("/a", size: 30, age: 10), file("/b", size: 10, age: 30), file("/c", size: 20, age: 20), dir("/d")]
        let store = store { _ in entries }
        await store.send(.onAppear) { $0.listing = .loading }
        await store.receive(.listed(path: "/", entries)) { $0.listing = .loaded(entries) }
        await store.send(.sort(.size)) { $0.sortColumn = .size }
        #expect(store.state.entries.map(\.name) == ["d", "b", "c", "a"])
        await store.send(.sort(.size)) { $0.sortAscending = false }
        #expect(store.state.entries.map(\.name) == ["d", "a", "c", "b"])
        await store.send(.sort(.modified)) { $0.sortColumn = .modified; $0.sortAscending = true }
        #expect(store.state.entries.map(\.name) == ["d", "b", "c", "a"])
    }

    @Test func S53_emptyFolder() async {
        let store = store { _ in [] }
        await store.send(.onAppear) { $0.listing = .loading }
        await store.receive(.listed(path: "/", [])) { $0.listing = .loaded([]) }
        #expect(store.state.entries.isEmpty)
        #expect(FilesText.emptyFolder == "This folder is empty")
    }

    @Test func S54_textPreview() async {
        let store = store()
        await store.send(.onAppear) { $0.listing = .loading }
        await store.receive(.listed(path: "/", rootEntries)) { $0.listing = .loaded(rootEntries) }
        await store.send(.select("/alpha.txt")) { $0.selection = "/alpha.txt"; $0.preview = .loading }
        await store.receive(.previewLoaded(path: "/alpha.txt", Data("hello\n".utf8))) { $0.preview = .text("hello\n", truncated: false) }
    }

    @Test func S55_noPreview() async {
        let big = file("/big.log", size: 5_000_000)
        let bin = file("/bin.dat", size: 4)
        let entries = [big, bin, dir("/etc")]
        let store = store(list: { _ in entries }, read: { _ in Data([0, 1, 2, 3]) })
        await store.send(.onAppear) { $0.listing = .loading }
        await store.receive(.listed(path: "/", entries)) { $0.listing = .loaded(entries) }
        await store.send(.select("/big.log")) { $0.selection = "/big.log"; $0.preview = .unavailable("Too big to preview (5 MB)") }
        await store.send(.select("/bin.dat")) { $0.selection = "/bin.dat"; $0.preview = .loading }
        await store.receive(.previewLoaded(path: "/bin.dat", Data([0, 1, 2, 3]))) { $0.preview = .unavailable(FilesText.noPreviewBinary) }
        await store.send(.select("/etc")) { $0.selection = "/etc"; $0.preview = .unavailable("This is a folder") }
    }

    @Test func S56_download() async {
        let saved = LockIsolated<[String]>([])
        let store = TestStore(initialState: FilesFeature.State(machine: "default", containerID: "web")) { FilesFeature() } withDependencies: {
            $0.archiveClient.listing = { _, _, _ in FileListing(entries: rootEntries) }
            $0.archiveClient.read = { _, _, _, _ in Data("hello\n".utf8) }
            $0.filesSaveClient.saveToDownloads = { name, _ in saved.withValue { $0.append(name) }; return URL(fileURLWithPath: "/tmp/\(name)") }
            $0.continuousClock = ImmediateClock()
        }
        await store.send(.onAppear) { $0.listing = .loading }
        await store.receive(.listed(path: "/", rootEntries)) { $0.listing = .loaded(rootEntries) }
        await store.send(.download)
        await store.send(.select("/alpha.txt")) { $0.selection = "/alpha.txt"; $0.preview = .loading }
        await store.receive(.previewLoaded(path: "/alpha.txt", Data("hello\n".utf8))) { $0.preview = .text("hello\n", truncated: false) }
        await store.send(.download)
        await store.receive(.downloaded("alpha.txt")) { $0.toast = "Saved alpha.txt to Downloads" }
        await store.receive(.dismissToast) { $0.toast = nil }
        #expect(saved.value == ["alpha.txt"])
        await store.send(.downloadFailed("Could not save alpha.txt: disk full")) { $0.toast = "Could not save alpha.txt: disk full" }
        await store.receive(.dismissToast) { $0.toast = nil }
    }

    @Test func S57_copyPath() async {
        let copied = LockIsolated<[String]>([])
        let store = TestStore(initialState: FilesFeature.State(machine: "default", containerID: "web", path: "/etc")) { FilesFeature() } withDependencies: {
            $0.hostClient.copy = { text in copied.withValue { $0.append(text) } }
            $0.continuousClock = ImmediateClock()
        }
        await store.send(.copyPath) { $0.toast = "Copied" }
        await store.receive(.dismissToast) { $0.toast = nil }
        #expect(copied.value == ["/etc"])
    }

    @Test func S58_listingError() async {
        let fail = LockIsolated(true)
        let store = store { _ in
            if fail.value { throw DeskError(.invalidInput, "No folder /x in the container", recovery: "Go up") }
            return rootEntries
        }
        await store.send(.onAppear) { $0.listing = .loading }
        await store.receive(.listFailed(path: "/", DeskError(.invalidInput, "No folder /x in the container", recovery: "Go up"))) {
            $0.listing = .failed(message: "No folder /x in the container", recovery: "Go up")
        }
        fail.setValue(false)
        await store.send(.refresh) { $0.listing = .loading }
        await store.receive(.listed(path: "/", rootEntries)) { $0.listing = .loaded(rootEntries) }
    }

    @Test func S59_longNamesManyRowsCommands() {
        let many = (0..<500).map { file("/f\($0)", size: Int64($0)) }
        #expect(FilesMath.sorted(many, by: .size, ascending: false).first?.name == "f499")
        let link = FileEntry(path: "/usr/bin/sh", name: "sh", kind: .symlink, mode: "lrwxrwxrwx", linkTarget: "../lib/busybox")
        #expect(FilesMath.resolve(link: link) == "/usr/lib/busybox")
        #expect(FilesMath.resolve(link: FileEntry(path: "/bin", name: "bin", kind: .symlink, linkTarget: "/usr/bin")) == "/usr/bin")
        #expect(FilesCommands.commands.map(\.id) == ["containers-files-up", "containers-files-copy-path", "containers-files-download"])
    }

    /// A volume's Files tab browses from /volume: Up and the path bar stop there (the helper's own system above is not the volume);
    /// a container's root stays "/".
    @Test func S61_upStopsAtTheRoot() async {
        let store = TestStore(initialState: FilesFeature.State(machine: "default", containerID: "helper", name: "data", path: "/volume", root: "/volume")) {
            FilesFeature()
        } withDependencies: {
            $0.archiveClient.listing = { _, _, path in FileListing(entries: [dir(path + "/sub")]) }
            $0.continuousClock = ImmediateClock()
        }
        store.exhaustivity = .off
        #expect(!store.state.canGoUp)
        #expect(store.state.crumbs.map(\.path) == ["/volume"])
        await store.send(.up)
        #expect(store.state.path == "/volume")
        await store.send(.navigate("/volume/sub"))
        #expect(store.state.canGoUp && store.state.crumbs.map(\.path) == ["/volume", "/volume/sub"])
        await store.send(.up)
        await store.skipReceivedActions(strict: false)
        #expect(store.state.path == "/volume")
        // A path above the root (an old link, a typed path) lands on the root.
        await store.send(.navigate("/etc"))
        #expect(store.state.path == "/volume")
        await store.send(.navigate("/volumes-other"))
        #expect(store.state.path == "/volume")
        // A container's browser still reaches "/".
        let container = FilesFeature.State(machine: "default", containerID: "web", path: "/etc")
        #expect(container.root == "/" && container.canGoUp && container.crumbs.first?.path == "/")
    }
}
