import AppKit
import SwiftUI
import Testing
@testable import CastleDesign

@MainActor private func render<V: View>(_ view: V, dark: Bool, scale: CGFloat = 1) -> CGImage? {
    let root = PaletteRoot { view }.environment(\.colorScheme, dark ? .dark : .light).environment(\.isStaticRender, true)
    let renderer = ImageRenderer(content: root)
    renderer.scale = scale
    return renderer.cgImage
}

private func pixel(_ image: CGImage, x: Int, y: Int) -> NSColor? {
    NSBitmapImageRep(cgImage: image).colorAt(x: x, y: y)?.usingColorSpace(.sRGB)
}

/// CIE L* of an sRGB colour.
private func lightness(_ c: NSColor) -> Double {
    func lin(_ v: Double) -> Double { v <= 0.04045 ? v / 12.92 : pow((v + 0.055) / 1.055, 2.4) }
    let y = 0.2126 * lin(c.redComponent) + 0.7152 * lin(c.greenComponent) + 0.0722 * lin(c.blueComponent)
    return y > 0.008856 ? 116 * pow(y, 1.0 / 3) - 16 : 903.3 * y
}

@MainActor @Suite struct SharedPiecesSurfaceTests {
    @Test func everySurfaceRendersInLightAndDark() {
        let ids = SharedPiecesGallery.surfaces.map(\.id)
        #expect(Set(ids).count == ids.count)
        for id in ["engine-off.stopped", "engine-off.starting", "engine-off.none", "engine-off.no-colima", "engine-off.failed",
                   "step-progress.running", "step-progress.failed", "sheet-surface"] {
            #expect(ids.contains(id), "missing \(id)")
        }
        for surface in SharedPiecesGallery.surfaces {
            for dark in [false, true] {
                let image = render(surface.make().frame(width: surface.width, height: surface.height), dark: dark)
                #expect(image != nil, "\(surface.id) dark=\(dark)")
                #expect(image?.width == Int(surface.width))
            }
        }
    }

    /// design.sheet-surface: the sheet is 470 wide whatever narrower width a caller passes, and its foot's buttons are 24 high.
    @Test func sheetSurfaceFrame() throws {
        #expect(SheetSurface<EmptyView, EmptyView>.standardWidth == 470)
        #expect(SheetSurface<EmptyView, EmptyView>.titleSize == 15)
        #expect(SheetSurface<EmptyView, EmptyView>.inset == 20)
        #expect(SheetSurface<EmptyView, EmptyView>.footerButtonHeight == 24)
        let narrow = try #require(render(SheetSurface(title: "New Network", width: 440) { Color.clear.frame(height: 20) } footer: { Spacer() }, dark: false))
        #expect(narrow.width == 470)
        let wide = try #require(render(SheetSurface(title: "Pull Image", width: 560) { Color.clear.frame(height: 20) } footer: { Spacer() }, dark: false))
        #expect(wide.width == 560)
        // A regular button in the foot is 24 high; outside a foot it keeps the 30 pt control height.
        let inFoot = try #require(render(Button("Cancel") {}.buttonStyle(.castle(.secondary)).environment(\.inSheetFooter, true).fixedSize(), dark: false))
        #expect(inFoot.height == 24)
        let outside = try #require(render(Button("Cancel") {}.buttonStyle(.castle(.secondary)).fixedSize(), dark: false))
        #expect(outside.height == 30)
    }

    /// design.sheet-surface in dark: the sheet's fill stands off the page behind it by at least 8 of lightness (M38).
    @Test func darkSheetStandsOffThePage() throws {
        let surface = try #require(SharedPiecesGallery.surfaces.first { $0.id == "sheet-surface" })
        for dark in [true, false] {
            let image = try #require(render(surface.make().frame(width: surface.width, height: surface.height), dark: dark))
            let backdrop = try #require(pixel(image, x: 5, y: 5))
            let sheet = try #require(pixel(image, x: 25 + 8, y: image.height / 2))       // inside the sheet, in its left inset
            let difference = abs(lightness(sheet) - lightness(backdrop))
            if dark { #expect(difference >= 8, "dark sheet L* \(lightness(sheet)) vs page \(lightness(backdrop))") }
        }
    }

    /// The engine-off states keep one layout: the starting state is as tall as the stopped one (no jump when Start is pressed).
    @Test func startingKeepsTheStoppedLayout() throws {
        func height(_ kind: EngineOffKind) throws -> Int {
            let view = EngineOffView(kind: kind, noun: "containers", idPrefix: "t").fixedSize(horizontal: false, vertical: true).frame(width: 600)
            return try #require(render(view, dark: false)).height
        }
        let stopped = try height(.stopped(machine: "default", otherRunning: nil))
        let starting = try height(.starting(machine: "default", step: "Starting Docker…", elapsed: "0:12"))
        #expect(abs(stopped - starting) <= 1, "stopped \(stopped) starting \(starting)")
    }
}

@Suite struct EngineOffWordsTests {
    @Test func words() {
        let stopped = EngineOffKind.stopped(machine: "default", otherRunning: "work")
        #expect(EngineOffWords.title(stopped) == "default is stopped")
        #expect(EngineOffWords.line(stopped, noun: "containers") == "Docker runs inside this machine. Start it to see your containers.")
        #expect(EngineOffWords.otherLine(stopped) == "work is running.")
        #expect(EngineOffWords.primary(stopped) == "Start default")
        #expect(EngineOffWords.title(.starting(machine: "default", step: "Starting Docker…", elapsed: "0:12")) == "Starting default…")
        #expect(EngineOffWords.line(.starting(machine: "default", step: "Starting Docker…", elapsed: "0:12"), noun: "x") == "Starting Docker… 0:12")
        #expect(EngineOffWords.title(.creating(machine: "default", step: nil, elapsed: nil)) == "Creating default…")
        #expect(EngineOffWords.primary(.creating(machine: "default", step: nil, elapsed: nil)) == nil)
        #expect(EngineOffWords.title(.failed(machine: "default", message: "boom")) == "default didn't start")
        #expect(EngineOffWords.line(.failed(machine: "default", message: "boom"), noun: "x") == "boom.")
        #expect(EngineOffWords.title(.noMachine) == "No Colima machine yet")
        #expect(EngineOffWords.line(.noMachine, noun: "x") == "Docker runs inside a Colima machine. Create the default one to start using docker.")
        #expect(EngineOffWords.primary(.noMachine) == "Create Default Machine")
        #expect(EngineOffWords.title(.noColima) == "Colima is not installed")
        #expect(EngineOffWords.primary(.noColima) == "Check Again")
    }

    /// Every Docker page says the same thing except its noun; the Kubernetes pages say Kubernetes runs inside the machine, per machine.
    @Test func samePerPageExceptTheNoun() {
        let kind = EngineOffKind.stopped(machine: "default", otherRunning: nil)
        let lines = ["containers", "images", "volumes", "networks", "activity"].map { EngineOffWords.line(kind, noun: $0) }
        #expect(Set(lines.map { $0.replacingOccurrences(of: #"your \w+\."#, with: "", options: .regularExpression) }).count == 1)
        #expect(EngineOffWords.line(kind, noun: "pods") == "Kubernetes runs inside this machine and is turned on for each machine. Start it to see your pods.")
        #expect(EngineOffWords.line(kind, noun: "services") == "Kubernetes runs inside this machine and is turned on for each machine. Start it to see your services.")
    }

    @Test func progressWords() {
        #expect(ProgressWord.loading("containers") == "Loading containers…")
        #expect(ProgressWord.busy(.starting, "default") == "Starting default…")
        #expect(ProgressWord.busy(.applying, "work") == "Applying changes to work…")
        #expect(Sentences.cannotUndo(consequence: "Its data is deleted") == "Its data is deleted. This can't be undone.")
        #expect(Sentences.notInstalledHeader == "Colima not installed")
    }
}

/// EV2-10: the engine-starting time ticks each second between state updates, in the same "m:ss" form.
@MainActor @Suite struct TickingStepLineTests {
    @Test func ticksEachSecondFromTheGivenTime() {
        let start = Date(timeIntervalSince1970: 1_000)
        #expect(TickingStepLine.seconds("0:12") == 12 && TickingStepLine.seconds("1:02:03") == 3723 && TickingStepLine.seconds("soon") == nil)
        #expect(TickingStepLine.ticked("0:03", since: start, now: start) == "0:03")
        #expect(TickingStepLine.ticked("0:03", since: start, now: start + 1.4) == "0:04")
        #expect(TickingStepLine.ticked("0:59", since: start, now: start + 2) == "1:01")
        #expect(TickingStepLine.ticked("59:59", since: start, now: start + 1) == "1:00:00")
        #expect(TickingStepLine.ticked(nil, since: start, now: start + 5) == nil)
    }
}
