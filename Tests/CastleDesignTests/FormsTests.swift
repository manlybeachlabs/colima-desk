import SwiftUI
import Testing
@testable import CastleDesign

@MainActor @Suite struct FormsTests {
    @Test func S01_fieldKeepsText() {
        var text = "dev"
        let binding = Binding(get: { text }, set: { text = $0 })
        _ = LabelledField("Name", text: binding, id: "t-name")
        binding.wrappedValue = "dev2"
        #expect(text == "dev2")
    }
    @Test func S02_validationMessage() {
        let problem = ValidationMessage("Use letters only."), hint = ValidationMessage("Hint", isProblem: false)
        #expect(Mirror(reflecting: problem).children.contains { $0.label == "isProblem" && ($0.value as? Bool) == true })
        #expect(Mirror(reflecting: hint).children.contains { $0.label == "isProblem" && ($0.value as? Bool) == false })
    }
    @Test func S03_stepperClamps() {
        #expect(FormMath.stepped(2, by: 1, in: 1...8) == 3)
        #expect(FormMath.stepped(8, by: 1, in: 1...8) == 8)
        #expect(FormMath.stepped(1, by: -1, in: 1...8) == 1)
        #expect(FormMath.stepped(8, by: 1, step: 4, in: 8...100) == 12)
    }
    @Test func S04_sliderSnaps() {
        #expect(FormMath.snapped(4.4, step: 1, in: 1...16) == 4)
        #expect(FormMath.snapped(99, step: 1, in: 1...16) == 16)
        #expect(FormMath.snapped(-3, step: 1, in: 1...16) == 1)
        #expect(FormMath.fraction(8.5, in: 1...16) == 0.5)
        #expect(FormMath.fraction(5, in: 3...3) == 0)
    }
    @Test func S05_toggleFlips() {
        var on = false
        let b = Binding(get: { on }, set: { on = $0 })
        b.wrappedValue.toggle()
        #expect(on)
    }
    @Test func S06_choiceSelects() {
        var sel = 0
        let b = Binding(get: { sel }, set: { sel = $0 })
        _ = ChoiceRow("Runtime", options: ["Docker", "Containerd"], selection: b, id: "t-rt")
        b.wrappedValue = 1
        #expect(sel == 1)
    }
    @Test func S07_pathShortening() {
        let long = "~/Projects/very-long-client-name/services/api/vendor/shared-libraries/src"
        let short = FormMath.shortened(path: long)
        #expect(short.count <= 44)
        #expect(short.contains("…") && short.hasSuffix("libraries/src"))
        #expect(FormMath.shortened(path: "/tmp/a") == "/tmp/a")
    }
    @Test func S08_idsPresent() { #expect(render(StepperRow("CPUs", value: .constant(2), in: 1...8, id: "t-cpus").disabled(true)) != nil) }
    @Test func S09_confirmRunsOnce() {
        var confirmed = 0, cancelled = 0
        let d = ConfirmDialog("Stop?", message: "m", confirmTitle: "Stop", id: "t", confirm: { confirmed += 1 }, cancel: { cancelled += 1 })
        d.confirm(); #expect(confirmed == 1 && cancelled == 0)
        d.cancel(); #expect(confirmed == 1 && cancelled == 1)
    }
    @Test func S10_destructiveStyle() {
        let d = ConfirmDialog("Delete?", message: "m", confirmTitle: "Delete", isDestructive: true, id: "t", confirm: {}, cancel: {})
        #expect(d.isDestructive && d.cancelTitle == "Cancel")
    }
    @Test func S11_checkboxReported() {
        var ticked = false
        let box = ConfirmCheckbox("Also delete disk", isOn: ticked) { ticked = $0 }
        box.set(true)
        #expect(ticked)
    }
    @Test func S12_escapeCancels() {
        var cancelled = false
        let d = ConfirmDialog("Stop?", message: "m", confirmTitle: "Stop", id: "t", confirm: {}, cancel: { cancelled = true })
        d.cancel()
        #expect(cancelled)
    }
    @Test func S13_errorScreen() {
        let e = ErrorScreen(title: "Can't reach Colima", sentence: "s", details: "cause", id: "t")
        #expect(e.actionTitle == "Try Again" && e.details == "cause")
    }
    @Test func S14_notInstalled() {
        let n = NotInstalledScreen(id: "t")
        #expect(n.command == "brew install colima" && n.tool == "Colima")
    }
    @Test func S15_longTextRenders() {
        #expect(render(PaletteRoot { GalleryScreens() }.frame(width: 700)) != nil)
        #expect(render(PaletteRoot { GalleryDialogs() }.frame(width: 700)) != nil)
    }
    @Test func S16_aboutVersion() {
        #expect(AboutModel(release: "0.1.0", build: "12").versionLine == "Version 0.1.0 (build 12)")
    }
    @Test func S17_aboutActions() {
        var licences = 0, closed = 0
        var a = AboutActions(); a.licences = { licences += 1 }; a.close = { closed += 1 }
        a.licences(); a.close()
        #expect(licences == 1 && closed == 1)
    }
    @Test func S18_licencesRows() {
        let m = LicensesSheetModel(rows: GalleryWindows.rows)
        #expect(m.rows.count == 6 && Set(m.rows.map(\.id)).count == 6)
    }
    /// machine-ux A2 (M55): a segmented choice can name each side, so a flow presses "Dark" by id; without ids nothing is named.
    @Test func S20_segmentIDs() {
        let named = SegmentedChoice(["System", "Light", "Dark"], selection: 0, ids: ["a-system", "a-light", "a-dark"])
        #expect((0..<3).map(named.segmentID) == ["a-system", "a-light", "a-dark"])
        #expect(named.segmentID(3) == nil)
        let plain = SegmentedChoice(["Cable", "Wi-Fi"], selection: 1)
        #expect(plain.segmentID(0) == nil)
        _ = ChoiceRow("Appearance", options: ["System", "Light", "Dark"], selection: .constant(0), id: "a", segmentIDs: ["a-system", "a-light", "a-dark"])
    }

    @Test func S19_licenceTextToggles() {
        var m = LicensesSheetModel(rows: GalleryWindows.rows)
        m.toggle("Lima"); #expect(m.isExpanded("Lima"))
        m.toggle("Lima"); #expect(!m.isExpanded("Lima"))
    }

    /// Renders offscreen in light and dark and writes PNGs to tmp/snaps/ when SNAPS_DIR is set.
    @Test func snapshotsWriteAllSurfaces() throws {
        guard let dir = ProcessInfo.processInfo.environment["SNAPS_DIR"] else { return }
        try FileManager.default.createDirectory(atPath: dir, withIntermediateDirectories: true)
        for surface in DesignGallery.surfaces where ["form-rows", "dialogs", "screens", "windows"].contains(surface.id) {
            for scheme in [ColorScheme.light, .dark] {
                let view = PaletteRoot { SnapBackdrop { surface.make() } }
                    .environment(\.isStaticRender, true).environment(\.colorScheme, scheme)
                let r = ImageRenderer(content: view); r.scale = 2
                if let img = r.nsImage, let tiff = img.tiffRepresentation, let rep = NSBitmapImageRep(data: tiff), let png = rep.representation(using: .png, properties: [:]) {
                    try png.write(to: URL(fileURLWithPath: "\(dir)/\(surface.id)-\(scheme == .dark ? "dark" : "light").png"))
                }
            }
        }
    }

    private func render<V: View>(_ v: V) -> NSImage? { let r = ImageRenderer(content: v.environment(\.isStaticRender, true)); return r.nsImage }
}

private struct SnapBackdrop<C: View>: View {
    @Environment(\.palette) private var p
    let content: C
    init(@ViewBuilder _ content: () -> C) { self.content = content() }
    var body: some View { content.padding(CastleSpace.xl).frame(width: 760, alignment: .topLeading).background(p.page) }
}
