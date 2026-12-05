// Accessibility driver: one command, one JSON answer. Only Accessibility API calls (AXUIElementPerformAction,
// AXUIElementSetAttributeValue, reads). No CGEvent, no pointer, no key events. Compiled on first use by Scripts/ui/axlib.py.
//   axdriver check
//   axdriver tree PID [--menubar]
//   axdriver find PID ID            -> {"found":bool, ...node}   (an ID with `*` is a glob: images-row-*-1.36 finds a row by its tag, not its image id)
//   axdriver press PID ID           (AXPress)
//   axdriver set PID ID VALUE       (text field: focus + replace the selected text; slider: AXIncrement/AXDecrement to a number; else AXValue)
//   axdriver get PID ID             (value, title, enabled, selected)
//   axdriver select PID ID          (AXSelected = true)
//   axdriver menu PID "Menu>Item"   (AXPress on a menu bar item by titles)
import ApplicationServices
import AppKit
import Foundation

let args = Array(CommandLine.arguments.dropFirst())

func emit(_ object: Any) -> Never {
    let data = (try? JSONSerialization.data(withJSONObject: object, options: [.sortedKeys])) ?? Data("{}".utf8)
    FileHandle.standardOutput.write(data + Data("\n".utf8))
    exit(0)
}
func fail(_ message: String, code: Int32 = 1) -> Never {
    FileHandle.standardError.write(Data((message + "\n").utf8))
    exit(code)
}
func attribute(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
    var value: CFTypeRef?
    return AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success ? value : nil
}
func text(_ value: CFTypeRef?) -> String? {
    if let s = value as? String { return s }
    if let n = value as? NSNumber { return n.stringValue }
    return nil
}
func children(_ element: AXUIElement) -> [AXUIElement] { (attribute(element, kAXChildrenAttribute) as? [AXUIElement]) ?? [] }
func describe(_ element: AXUIElement) -> [String: Any] {
    var node: [String: Any] = [:]
    let keys: [(String, String)] = [("role", kAXRoleAttribute), ("title", kAXTitleAttribute), ("desc", kAXDescriptionAttribute),
                                    ("value", kAXValueAttribute), ("id", kAXIdentifierAttribute)]
    for (key, name) in keys { if let s = text(attribute(element, name)), !s.isEmpty { node[key] = String(s.prefix(400)) } }
    if let raw = attribute(element, kAXSizeAttribute), CFGetTypeID(raw) == AXValueGetTypeID() {
        var size = CGSize.zero
        if AXValueGetValue(raw as! AXValue, .cgSize, &size) { node["w"] = Int(size.width.rounded()); node["h"] = Int(size.height.rounded()) }
    }
    if let raw = attribute(element, kAXPositionAttribute), CFGetTypeID(raw) == AXValueGetTypeID() {
        var point = CGPoint.zero
        if AXValueGetValue(raw as! AXValue, .cgPoint, &point) { node["x"] = Int(point.x.rounded()); node["y"] = Int(point.y.rounded()) }
    }
    for (key, name) in [("enabled", kAXEnabledAttribute), ("selected", kAXSelectedAttribute), ("focused", kAXFocusedAttribute)] {
        if let b = attribute(element, name) as? Bool { node[key] = b }
    }
    return node
}
func roots(_ app: AXUIElement, menubar: Bool = false) -> [AXUIElement] {
    var list = (attribute(app, kAXWindowsAttribute) as? [AXUIElement]) ?? []
    if menubar, let bar = attribute(app, kAXMenuBarAttribute) { list.append(bar as! AXUIElement) }
    return list
}
func find(_ app: AXUIElement, id: String) -> AXUIElement? {
    var budget = 20000
    func visit(_ element: AXUIElement) -> AXUIElement? {
        budget -= 1
        if budget < 0 { return nil }
        if let own = text(attribute(element, kAXIdentifierAttribute)), own == id || (id.contains("*") && fnmatch(id, own, 0) == 0) { return element }
        for child in children(element) { if let hit = visit(child) { return hit } }
        return nil
    }
    for root in roots(app) { if let hit = visit(root) { return hit } }
    return nil
}
func appElement() -> AXUIElement {
    guard args.count > 1, let pid = pid_t(args[1]) else { fail("\(args[0]): a process id is needed") }
    let app = AXUIElementCreateApplication(pid)
    AXUIElementSetMessagingTimeout(app, 5)
    return app
}
func target(_ app: AXUIElement) -> AXUIElement {
    guard args.count > 2 else { fail("\(args[0]): an accessibility id is needed") }
    guard let el = find(app, id: args[2]) else { fail("no element with id \(args[2])", code: 3) }
    return el
}

guard let command = args.first else { fail("usage: axdriver check|tree|find|press|set|get|select|menu") }
switch command {
case "check":
    emit(["trusted": AXIsProcessTrusted()])
case "tree":
    let app = appElement()
    var nodes: [[String: Any]] = []
    func walk(_ e: AXUIElement, _ depth: Int) {
        if nodes.count >= 6000 || depth > 40 { return }
        var n = describe(e); n["depth"] = depth; nodes.append(n)
        for c in children(e) { walk(c, depth + 1) }
    }
    for r in roots(app, menubar: args.contains("--menubar")) { walk(r, 0) }
    emit(["nodes": nodes])
case "find":
    let app = appElement()
    guard args.count > 2 else { fail("find PID ID") }
    if let el = find(app, id: args[2]) { var n = describe(el); n["found"] = true; emit(n) }
    emit(["found": false])
case "press":
    let app = appElement()
    let el = target(app)
    let r = AXUIElementPerformAction(el, kAXPressAction as CFString)
    if r != .success { fail("AXPress on \(args[2]) failed: \(r.rawValue)", code: 4) }
    emit(["ok": true])
case "set":
    let app = appElement()
    let el = target(app)
    guard args.count > 3 else { fail("set PID ID VALUE") }
    let value = args[3]
    let role = text(attribute(el, kAXRoleAttribute)) ?? ""
    var actions: CFArray?
    AXUIElementCopyActionNames(el, &actions)
    let names = (actions as? [String]) ?? []
    // An adjustable control (a slider or stepper drawn by SwiftUI): step with AXIncrement / AXDecrement until its value reads the number.
    if let goal = Double(value), names.contains(kAXIncrementAction as String), role != "AXTextField", role != "AXTextArea" {
        // The value may be a number or a text such as "3 CPUs" (AXValue, else AXValueDescription): the first number in it counts.
        func raw() -> String? { text(attribute(el, kAXValueAttribute)) ?? text(attribute(el, "AXValueDescription")) }
        func current() -> Double? {
            guard let raw = raw(), let start = raw.firstIndex(where: \.isNumber) else { return nil }
            return Double(raw[start...].prefix { $0.isNumber || $0 == "." })
        }
        for _ in 0..<200 {
            guard let now = current() else { fail("set \(args[2]): its value is not a number (\(raw() ?? "no value"), role \(role))", code: 4) }
            if abs(now - goal) < 0.0001 { emit(["ok": true]) }
            let action = now < goal ? kAXIncrementAction : kAXDecrementAction
            if AXUIElementPerformAction(el, action as CFString) != .success { fail("set \(args[2]): \(action) failed", code: 4) }
            usleep(30_000)
            if let after = current(), abs(after - now) < 0.0001 { fail("set \(args[2]): the value stays at \(now)", code: 4) }
        }
        fail("set \(args[2]): did not reach \(value)", code: 4)
    }
    // A text field: focus it, select its text and replace the selection, which goes through the text system (and so reaches a
    // SwiftUI binding); a plain AXValue write changes the cell but not the binding. Fall back to AXValue for anything else.
    if role == "AXTextField" || role == "AXTextArea" || role == "AXComboBox" {
        AXUIElementSetAttributeValue(el, kAXFocusedAttribute as CFString, kCFBooleanTrue)
        usleep(50_000)
        let length = (text(attribute(el, kAXValueAttribute)) ?? "").utf16.count
        var range = CFRange(location: 0, length: length)
        if let all = AXValueCreate(.cfRange, &range),
           AXUIElementSetAttributeValue(el, kAXSelectedTextRangeAttribute as CFString, all) == .success,
           AXUIElementSetAttributeValue(el, kAXSelectedTextAttribute as CFString, value as CFString) == .success {
            usleep(50_000)
            if text(attribute(el, kAXValueAttribute)) == value { emit(["ok": true, "via": "selected-text"]) }
        }
    }
    let r = AXUIElementSetAttributeValue(el, kAXValueAttribute as CFString, value as CFString)
    if r != .success { fail("set value on \(args[2]) failed: \(r.rawValue)", code: 4) }
    emit(["ok": true])
case "windows":     // every window of the app: role, id, title, frame
    let app = appElement()
    emit(["nodes": roots(app).map { describe($0) }])
case "measure":     // measure PID ID [size] [weight]: the natural width of the element's text (desc, title or value) in the system font
    let app = appElement()
    let node = describe(target(app))
    let label = (node["desc"] ?? node["title"] ?? node["value"] ?? "") as? String ?? ""
    let size = args.count > 3 ? CGFloat(Double(args[3]) ?? 13) : 13
    let weight: NSFont.Weight = args.count > 4 && args[4] == "regular" ? .regular : .medium
    let width = (label as NSString).size(withAttributes: [.font: NSFont.systemFont(ofSize: size, weight: weight)]).width
    emit(["text": label, "textWidth": Double(width), "w": node["w"] ?? 0])
case "get":
    let app = appElement()
    emit(describe(target(app)))
case "select":
    let app = appElement()
    let el = target(app)
    var r = AXUIElementSetAttributeValue(el, kAXSelectedAttribute as CFString, kCFBooleanTrue)
    if r != .success { r = AXUIElementPerformAction(el, kAXPressAction as CFString) }
    if r != .success { fail("select \(args[2]) failed: \(r.rawValue)", code: 4) }
    emit(["ok": true])
case "menu":
    let app = appElement()
    // `--extras`: the menu of the app's status item (the menu bar extra) instead of the app menu: its one item is pressed to open the menu.
    let extras = args.contains("--extras")
    guard args.count > 2, let bar = attribute(app, extras ? "AXExtrasMenuBar" : kAXMenuBarAttribute) else { fail("menu PID Menu>Item [--extras]", code: 3) }
    var current = bar as! AXUIElement
    if extras {
        guard let item = children(current).first else { fail("the app has no status item", code: 3) }
        _ = AXUIElementPerformAction(item, kAXPressAction as CFString)
        usleep(400_000)
        current = item
    }
    for title in args[2].split(separator: ">").map({ String($0).trimmingCharacters(in: .whitespaces) }) {
        // The root menu items are rebuilt after a state change (a row pressed, a menu item chosen): for a moment an item shows without its
        // press action or disabled. Wait (up to 4 s) until the titled item is enabled and offers AXPress, then press it.
        var hit: AXUIElement?
        var seen = false
        let deadline = Date().addingTimeInterval(4)
        repeat {
            var stack = children(current)
            var next: AXUIElement?
            while let e = stack.popLast() {
                if text(attribute(e, kAXTitleAttribute)) == title { next = e; break }
                if text(attribute(e, kAXRoleAttribute)) == "AXMenu" { stack.append(contentsOf: children(e)) }
            }
            if let candidate = next {
                seen = true
                var actions: CFArray?
                AXUIElementCopyActionNames(candidate, &actions)
                let names = (actions as? [String]) ?? []
                if (attribute(candidate, kAXEnabledAttribute) as? Bool) != false && names.contains(kAXPressAction as String) { hit = candidate; break }
            }
            usleep(100_000)
        } while Date() < deadline
        guard let hit else { fail(seen ? "menu item \(title) in \(args[2]) has no press action or is disabled" : "no menu item \(title) in \(args[2])", code: 3) }
        let r = AXUIElementPerformAction(hit, kAXPressAction as CFString)
        if r != .success { fail("press menu \(title) failed: \(r.rawValue)", code: 4) }
        let sub = children(hit)
        current = sub.first ?? hit
    }
    emit(["ok": true])
default:
    fail("unknown command \(command)")
}
