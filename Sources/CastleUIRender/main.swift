import AppKit
import DeskKit
import CastleDesign
import SwiftUI

// Renders registered snapshot surfaces offscreen to PNG (cut down from Castle's CastleUIRender):
//   CastleUIRender --surface <id|all> --scenario <name|all> --appearance light|dark|both --out tmp/snaps [--size own|1040x680|1280x800|all] [--scale 2] [--list]
// Files: <out>/<surface id>/<scenario>-<appearance>-<w>x<h>.png (w and h in points). `--surface` also takes a prefix ending in `*`
// (`containers.*`). A picture that renders blank (one flat colour) is an error: the exit status is 1 and it is named on stderr.

@MainActor
func render(arguments: [String]) -> Int32 {
    func option(_ name: String) -> String? {
        guard let index = arguments.firstIndex(of: name), index + 1 < arguments.count else { return nil }
        return arguments[index + 1]
    }
    let output = URL(fileURLWithPath: option("--out") ?? "tmp/snaps")
    let surfaceFilter = option("--surface") ?? "all"
    let scenarioFilter = option("--scenario") ?? "all"
    let appearance = option("--appearance") ?? "both"
    let sizeOption = option("--size") ?? "own"
    let scale = Double(option("--scale") ?? "2") ?? 2
    func fail(_ message: String) -> Int32 {
        FileHandle.standardError.write(Data("CastleUIRender: \(message)\n".utf8))
        return 2
    }
    guard ["light", "dark", "both"].contains(appearance) else { return fail("--appearance is light, dark or both") }
    guard scenarioFilter == "all" || Scenario(rawValue: scenarioFilter) != nil else {
        return fail("unknown scenario \(scenarioFilter) (\(Scenario.allCases.map(\.rawValue).joined(separator: ", ")))")
    }
    var sizes: [(Double, Double)?] = [nil]   // nil: the surface's own size
    switch sizeOption {
    case "own": break
    case "all": sizes = [nil, (1040, 680), (1280, 800)]
    default:
        let parts = sizeOption.split(separator: "x").compactMap { Double($0) }
        guard parts.count == 2 else { return fail("--size is own, all or <w>x<h>") }
        sizes = [(parts[0], parts[1])]
    }

    if arguments.contains("--help") || arguments.contains("-h") {
        print("""
        CastleUIRender: renders registered surfaces offscreen to PNG files. Without options it renders every surface (use --list to see them first).

        Usage:
          CastleUIRender [--surface <id|prefix*|all>] [--scenario <name|all>] [--appearance light|dark|both]
                         [--size own|<w>x<h>|all] [--scale <n>] [--out <folder>] [--list] [--selftest] [--help]

        Options:
          --surface     a surface id, a prefix ending in * (containers.*), or all (default all)
          --scenario    the fake world a surface is drawn on (busy-20, two-running, busy-200, ...) or all (default all)
          --appearance  light, dark or both (default both)
          --size        the surface's own size, 1040x680, 1280x800, any <w>x<h>, or all (default own)
          --scale       pixels per point (default 2)
          --out         the folder for the pictures (default tmp/snaps): <out>/<surface id>/<scenario>-<appearance>-<w>x<h>.png
          --list        print every surface (id, scenario, size) and exit
          --selftest    add two surfaces that prove the renderer: one that draws, one that stays blank
          --help, -h    this text

        A blank picture (one flat colour) is an error: exit status 1 and the picture is named on stderr.
        """)
        return 0
    }
    let all = RenderRegistry.surfaces
    let selected = all.filter { surface in
        let idMatches: Bool
        if surfaceFilter == "all" { idMatches = true }
        else if surfaceFilter.hasSuffix("*") { idMatches = surface.id.hasPrefix(String(surfaceFilter.dropLast())) }
        else { idMatches = surface.id == surfaceFilter }
        return idMatches && (scenarioFilter == "all" || surface.scenario.rawValue == scenarioFilter)
    }
    if arguments.contains("--list") {
        for surface in all { print("\(surface.id)\t\(surface.scenario.rawValue)\t\(Int(surface.width))x\(Int(surface.height))") }
        return 0
    }
    guard !selected.isEmpty else {
        return fail(all.isEmpty ? "no surface is registered (the features' Surfaces.swift lists are empty)" : "no surface matches --surface \(surfaceFilter) --scenario \(scenarioFilter)")
    }

    _ = NSApplication.shared
    var count = 0
    var blank: [String] = []
    for surface in selected {
        let schemes: [ColorScheme] = appearance == "light" ? [.light] : appearance == "dark" ? [.dark] : [.light, .dark]
        for size in sizes {
            let width = size?.0 ?? surface.width, height = size?.1 ?? surface.height
            for scheme in schemes {
                let name = "\(surface.scenario.rawValue)-\(scheme == .dark ? "dark" : "light")-\(Int(width))x\(Int(height)).png"
                let folder = output.appendingPathComponent(surface.id, isDirectory: true)
                try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
                let view = surface.make()
                    .environment(\.isStaticRender, true)
                    .environment(\.colorScheme, scheme)
                    .frame(width: width, height: height)
                    .background(scheme == .dark ? Color(white: 0.11) : Color(white: 0.96))
                let renderer = ImageRenderer(content: view)
                renderer.scale = scale
                guard let image = renderer.nsImage, let tiff = image.tiffRepresentation, let rep = NSBitmapImageRep(data: tiff),
                      let png = rep.representation(using: .png, properties: [:]) else {
                    FileHandle.standardError.write(Data("could not render \(surface.id) \(name)\n".utf8))
                    blank.append("\(surface.id)/\(name)")
                    continue
                }
                try? png.write(to: folder.appendingPathComponent(name))
                if isFlat(rep) { blank.append("\(surface.id)/\(name)") }
                count += 1
            }
        }
    }
    for name in blank { FileHandle.standardError.write(Data("blank or unrendered snapshot: \(name)\n".utf8)) }
    print("rendered \(count) images to \(output.path)\(blank.isEmpty ? "" : " (\(blank.count) BLANK)")")
    return blank.isEmpty ? 0 : 1
}

/// True when a sample of the picture's pixels holds at most two distinct colours (a flat fill, or a fill and a hairline).
func isFlat(_ rep: NSBitmapImageRep) -> Bool {
    var colours = Set<[CGFloat]>()
    let step = max(1, min(rep.pixelsWide, rep.pixelsHigh) / 64)
    for y in stride(from: 0, to: rep.pixelsHigh, by: step) {
        for x in stride(from: 0, to: rep.pixelsWide, by: step) {
            guard let colour = rep.colorAt(x: x, y: y) else { continue }
            colours.insert([colour.redComponent, colour.greenComponent, colour.blueComponent, colour.alphaComponent].map { ($0 * 255).rounded() })
            if colours.count > 2 { return false }
        }
    }
    return true
}

let status = MainActor.assumeIsolated { render(arguments: Array(CommandLine.arguments.dropFirst())) }
exit(status)
