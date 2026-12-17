// Colima Desk's own: written for the README and website pictures (MIT).
// Prints the window number of the app's largest on-screen window (owner "colima_desk" or "Colima Desk"), for `screencapture -l`.
import CoreGraphics
import Foundation
let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]]
var best: (CGFloat, Int)? = nil
for w in list {
  let owner = w[kCGWindowOwnerName as String] as? String ?? ""
  guard owner == "colima_desk" || owner == "Colima Desk", (w[kCGWindowLayer as String] as? Int) == 0 else { continue }
  let b = w[kCGWindowBounds as String] as! [String: CGFloat]
  let area = b["Width"]! * b["Height"]!
  if best == nil || area > best!.0 { best = (area, w[kCGWindowNumber as String] as! Int) }
}
if let (_, id) = best { print(id) } else { exit(1) }
