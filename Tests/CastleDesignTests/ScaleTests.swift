import AppKit
import SwiftUI
import Testing
@testable import CastleDesign

@Suite struct ScaleTests {
    @Test func sixTextSizes() { #expect(CastleScale.sizes == [11, 13, 15, 19, 20, 28]) }

    @Test(arguments: [(9.0, 9.0), (11.5, 11.0), (12.5, 13.0), (14.0, 15.0), (17.0, 15.0), (18.0, 19.0), (22.0, 20.0), (44.0, 28.0)])
    func sizesSnap(input: Double, expected: Double) { #expect(CastleScale.snap(CGFloat(input)) == CGFloat(expected)) }

    @Test(arguments: [(5.0, 5.0), (8.0, 8.0), (12.0, 14.0), (20.0, 22.0), (30.0, 26.0)])
    func radiiSnap(input: Double, expected: Double) { #expect(CastleRadius.snap(CGFloat(input)) == CGFloat(expected)) }

    @Test func spacesAreAscending() { #expect(CastleSpace.steps == CastleSpace.steps.sorted()); #expect(CastleSpace.steps.count == 6) }
    @Test func tileRadiusIsAQuarter() { #expect(CastleRadius.tile(44) == 11) }
}

@Suite struct FiguresTests {
    let en = PlainSize.outputLocale
    @Test func memory() {
        #expect(PlainSize.memory(mebibytes: 512) == "0.5 GB")
        #expect(PlainSize.memory(mebibytes: 8192) == "8 GB")
        #expect(PlainSize.memory(Int64(-5)) == "0 GB")
    }
    @Test func disk() {
        #expect(PlainSize.disk(0) == "0 KB")
        #expect(PlainSize.disk(12_300_000) == "12.3 MB")
        #expect(PlainSize.disk(64_000_000_000) == "64 GB")
        #expect(PlainSize.text(500_000) == "500 KB")
        #expect(PlainSize.text(2_000_000_000_000) == "2 TB")
    }
    @Test func dotWhateverTheRegion() {
        let de = Locale(identifier: "de_DE")
        #expect(PlainSize.number(39.9, fractionDigits: 1) == "39.9")
        #expect(PlainSize.number(39.9, fractionDigits: 1, locale: de) == "39,9")
        #expect(PlainSize.value(of: "4,5", locale: de) == 4.5)
    }
    @Test func speedAndCount() {
        #expect(PlainSize.speed(33_400_000) == "33 MB/s")
        #expect(PlainSize.speed(800_000) == "800 KB/s")
        #expect(PlainSize.count(1240) == "1,240")
    }
    @Test func sentencesJoin() {
        #expect(Sentences.join("Idle", nil, "5 containers") == "Idle. 5 containers")
        #expect(Sentences.join("Done!", "Next") == "Done! Next")
        #expect(Sentences.ended("Stopped") == "Stopped.")
    }
}

@Suite struct PaletteTests {
    @Test func accentIsTheBrandTeal() {
        #expect(Brand.accentLight == RGB(hex: 0x1FA88A))
        #expect(Brand.accentDark == RGB(hex: 0x3CC4A4))
    }
    @Test(arguments: [false, true], [false, true])
    func derivedTokensHoldTheirRatios(dark: Bool, increaseContrast: Bool) {
        let brand = Brand.accent(dark: dark)
        let set = AccentTokens.resolve(brand: brand, dark: dark, increaseContrast: increaseContrast)
        let need = increaseContrast ? 7.0 : 4.5
        let card = dark ? AccentTokens.cardDark : AccentTokens.cardLight
        let fill = RGB(NSColor(set.fill))!, link = RGB(NSColor(set.link))!
        #expect(fill.contrast(with: RGB(1, 1, 1)) >= need)
        #expect(link.contrast(with: card) >= need)
    }
    @Test func contrastMath() {
        #expect(abs(RGB(0, 0, 0).contrast(with: RGB(1, 1, 1)) - 21) < 0.001)
        #expect(RGB(hex: 0x1d1d1f).contrast(with: RGB(hex: 0xf3f3f6)) > 14)
    }
    @Test func increaseContrastDropsTheSelectedFillAndDrawsAnOutline() {
        let normal = Palette.resolve(dark: false), strong = Palette.resolve(dark: false, increaseContrast: true)
        #expect(!normal.increaseContrast && strong.increaseContrast && strong.glassOpaque && strong.glassRimWidth == 1.5)
        #expect(normal.glassRimWidth == 0.5 && !normal.glassOpaque)
    }
    @Test func reduceTransparencyIsOpaque() { #expect(Palette.resolve(dark: true, reduceTransparency: true).glassOpaque) }
    @Test func everyToneHasAColor() { for tone in Tone.allCases { _ = Palette.light.color(tone); _ = Palette.dark.ink(tone) } }
    @Test func statusShapeTones() {
        #expect(StatusShape.dot.tone == .green && StatusShape.triangle.tone == .red && StatusShape.arc.tone == .accent)
    }
}

@MainActor @Suite struct CopyConfirmationTests {
    @Test func saysCopiedThenGoesBack() async {
        let gate = AsyncStream<Void>.makeStream()
        let confirmation = CopyConfirmation(hold: 3, sleep: { _ in for await _ in gate.stream { return } })
        #expect(!confirmation.isCopied)
        #expect(confirmation.run { true })
        #expect(confirmation.isCopied)
        gate.continuation.yield()
        for _ in 0..<50 where confirmation.isCopied { await Task.yield() }
        #expect(!confirmation.isCopied)
    }
    @Test func aCopyThatFailedChangesNothing() {
        let confirmation = CopyConfirmation(sleep: { _ in })
        #expect(!confirmation.run { false })
        #expect(!confirmation.isCopied)
    }
    @Test func cancelTurnsItOff() {
        let confirmation = CopyConfirmation(sleep: { _ in try? await Task.sleep(for: .seconds(60)) })
        confirmation.run { true }
        confirmation.cancel()
        #expect(!confirmation.isCopied)
    }
    @Test func spokenLabel() {
        #expect(CopyButton.accessibilityLabel(title: "Copy", copied: true) == "Copied")
        #expect(CopyButton.accessibilityLabel(title: "Copy", copied: false) == "Copy")
    }
}

@MainActor @Suite struct GalleryTests {
    @Test func surfacesAreUniqueAndRender() {
        let ids = DesignGallery.surfaces.map(\.id)
        #expect(Set(ids).count == ids.count && ids.count >= 8)
        for dark in [false, true] {
            let view = PaletteRoot { DesignGallery() }
                .environment(\.colorScheme, dark ? .dark : .light)
                .environment(\.isStaticRender, true)
            let renderer = ImageRenderer(content: view)
            renderer.scale = 1
            #expect(renderer.cgImage != nil)
        }
    }
}

/// m5-look L-32: a selected `ListRow` takes the grey contract fill of the Containers list, not the green accent fill.
@MainActor @Suite struct ListRowSelectedFillTests {
    private func pixel(dark: Bool) -> (r: Int, g: Int, b: Int)? {
        let view = PaletteRoot { ListRow("web", subtitle: "nginx", symbol: "shippingbox", selected: true).frame(width: 240) }
            .environment(\.colorScheme, dark ? .dark : .light)
            .environment(\.isStaticRender, true)
        let renderer = ImageRenderer(content: view)
        renderer.scale = 1
        guard let image = renderer.cgImage else { return nil }
        let rep = NSBitmapImageRep(cgImage: image)
        guard let color = rep.colorAt(x: min(200, rep.pixelsWide - 4), y: rep.pixelsHigh / 2)?.usingColorSpace(.sRGB) else { return nil }
        return (Int(color.redComponent * 255), Int(color.greenComponent * 255), Int(color.blueComponent * 255))
    }
    @Test func selectedRowIsGreyNotAccent() throws {
        for dark in [false, true] {
            let p = try #require(pixel(dark: dark))
            #expect(abs(p.r - p.g) < 12 && abs(p.g - p.b) < 12, "selected row fill is not neutral grey (dark: \(dark)): \(p)")
        }
    }
}
