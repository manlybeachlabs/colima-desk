// pngstat FILE...  -> JSON lines {"file","width","height","distinct","blank"}; a picture is blank when it has at most 2 distinct colours
// in a sample of its pixels (one flat fill, or a fill and a hairline). Exit 0 always; the caller judges.
import AppKit
import Foundation

for path in CommandLine.arguments.dropFirst() {
    var entry: [String: Any] = ["file": path]
    if let image = NSImage(contentsOfFile: path), let cg = image.cgImage(forProposedRect: nil, context: nil, hints: nil) {
        let w = cg.width, h = cg.height
        var pixels = [UInt8](repeating: 0, count: w * h * 4)
        let space = CGColorSpaceCreateDeviceRGB()
        pixels.withUnsafeMutableBytes { raw in
            let ctx = CGContext(data: raw.baseAddress, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4, space: space,
                                bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
            ctx?.draw(cg, in: CGRect(x: 0, y: 0, width: w, height: h))
        }
        var colours = Set<UInt32>()
        let step = max(1, (w * h) / 200_000)
        var i = 0
        while i < w * h && colours.count < 64 {
            let o = i * 4
            colours.insert(UInt32(pixels[o]) << 24 | UInt32(pixels[o + 1]) << 16 | UInt32(pixels[o + 2]) << 8 | UInt32(pixels[o + 3]))
            i += step
        }
        entry["width"] = w; entry["height"] = h; entry["distinct"] = colours.count; entry["blank"] = colours.count <= 2
    } else {
        entry["error"] = "not a readable picture"; entry["blank"] = true
    }
    let data = try! JSONSerialization.data(withJSONObject: entry, options: [.sortedKeys])
    print(String(decoding: data, as: UTF8.self))
}
