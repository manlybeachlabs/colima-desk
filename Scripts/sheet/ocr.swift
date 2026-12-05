// ocr FILE...            -> JSON lines {"file","lines":[recognised text lines]} read with Apple Vision (on device, no network)
// ocr --render TEXT FILE -> writes a 480x240 PNG with TEXT drawn on it (the planted picture of the runner test)
import AppKit
import Foundation
import Vision

let args = Array(CommandLine.arguments.dropFirst())
if args.first == "--render", args.count == 3 {
    let size = NSSize(width: 480, height: 240)
    let image = NSImage(size: size)
    image.lockFocus()
    NSColor.white.setFill(); NSRect(origin: .zero, size: size).fill()
    (args[1] as NSString).draw(at: NSPoint(x: 140, y: 100), withAttributes: [.font: NSFont.systemFont(ofSize: 28), .foregroundColor: NSColor.black])
    image.unlockFocus()
    let rep = NSBitmapImageRep(data: image.tiffRepresentation!)!
    try! rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: args[2]))
    exit(0)
}
for path in args {
    var entry: [String: Any] = ["file": path, "lines": [String]()]
    if let image = NSImage(contentsOfFile: path), let cg = image.cgImage(forProposedRect: nil, context: nil, hints: nil) {
        let request = VNRecognizeTextRequest()
        request.recognitionLevel = .accurate
        request.usesLanguageCorrection = false
        request.recognitionLanguages = ["en-US"]
        try? VNImageRequestHandler(cgImage: cg, options: [:]).perform([request])
        entry["lines"] = (request.results ?? []).compactMap { $0.topCandidates(1).first?.string }
    } else {
        entry["error"] = "not a readable picture"
    }
    let data = try! JSONSerialization.data(withJSONObject: entry, options: [.sortedKeys])
    print(String(decoding: data, as: UTF8.self))
}
