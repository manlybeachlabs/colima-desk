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
//   axdriver resize PID W H         (the first window's size, through AXSize; the driver reads it back)
//   axdriver windowid PID           (the CGWindow numbers of the app's windows: {"ids":[...]})
//   axdriver showmenu PID ID        (AXShowMenu on the element: opens its context menu, no pointer)
//   axdriver menuitems PID          (titles, enabled and ids of the open context menu: {"open":bool,"items":[...]})
//   axdriver pressmenu PID TITLE    (AXPress on an item of the open context menu; "A>B" walks a submenu)
//   axdriver cancelmenu PID         (AXCancel on the open context menu)
//   axdriver press-label PID LABEL  (AXPress on the first element whose title, description or value is LABEL)
//   axdriver zoombutton PID ID      (the frame of the zoom button, the green one, of the window that holds the element)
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
        // A view on its way out can report a NaN or infinite frame: Int() on it traps (the driver died with exit -5 under a shared env).
        if AXValueGetValue(raw as! AXValue, .cgSize, &size), size.width.isFinite, size.height.isFinite { node["w"] = Int(size.width.rounded()); node["h"] = Int(size.height.rounded()) }
    }
    if let raw = attribute(element, kAXPositionAttribute), CFGetTypeID(raw) == AXValueGetTypeID() {
        var point = CGPoint.zero
        if AXValueGetValue(raw as! AXValue, .cgPoint, &point), point.x.isFinite, point.y.isFinite { node["x"] = Int(point.x.rounded()); node["y"] = Int(point.y.rounded()) }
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

/// The open context menu: an AXMenu that is not under the menu bar (found under the windows, then under the app itself).
func openContextMenu(_ app: AXUIElement) -> AXUIElement? {
    var budget = 20000
    func visit(_ element: AXUIElement) -> AXUIElement? {
        budget -= 1
        if budget < 0 { return nil }
        if text(attribute(element, kAXRoleAttribute)) == "AXMenu" { return element }
        for child in children(element) { if let hit = visit(child) { return hit } }
        return nil
    }
    for root in roots(app) { if let hit = visit(root) { return hit } }
    for child in children(app) where text(attribute(child, kAXRoleAttribute)) != "AXMenuBar" && text(attribute(child, kAXRoleAttribute)) != "AXWindow" {
        if let hit = visit(child) { return hit }
    }
    return nil
}
func waitForContextMenu(_ app: AXUIElement, seconds: Double = 3) -> AXUIElement? {
    let deadline = Date().addingTimeInterval(seconds)
    repeat { if let menu = openContextMenu(app) { return menu }; usleep(100_000) } while Date() < deadline
    return nil
}
func menuItems(_ menu: AXUIElement) -> [AXUIElement] { children(menu).filter { text(attribute($0, kAXRoleAttribute)) == "AXMenuItem" } }

guard let command = args.first else { fail("usage: axdriver check|tree|find|press|set|get|select|menu|resize|closewindow|windowid|showmenu|menuitems|pressmenu|cancelmenu|press-label") }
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
case "closewindow": // closewindow PID ID: presses the close button of the window that holds the element (what ⌘W does)
    let app = appElement()
    let el = target(app)
    guard let windowValue = attribute(el, kAXWindowAttribute) else { fail("no window holds \(args[2])", code: 4) }
    let window = windowValue as! AXUIElement
    guard let buttonValue = attribute(window, kAXCloseButtonAttribute) else { fail("the window of \(args[2]) has no close button", code: 4) }
    let r = AXUIElementPerformAction(buttonValue as! AXUIElement, kAXPressAction as CFString)
    if r != .success { fail("closing the window of \(args[2]) failed: \(r.rawValue)", code: 4) }
    emit(["ok": true])
case "zoombutton":  // zoombutton PID ID: the green window button's frame (AXZoomButton) of the window that holds the element
    let app = appElement()
    let el = target(app)
    guard let windowValue = attribute(el, kAXWindowAttribute) else { fail("no window holds \(args[2])", code: 4) }
    guard let zoom = attribute(windowValue as! AXUIElement, kAXZoomButtonAttribute) else { fail("the window of \(args[2]) has no zoom button", code: 4) }
    emit(describe(zoom as! AXUIElement))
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
    // A path whose titles hold ">" (">_ default · Running") comes tab-separated.
    for title in args[2].split(separator: args[2].contains("\t") ? "\t" : ">").map({ String($0).trimmingCharacters(in: .whitespaces) }) {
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
    // The status item's menu runs the chosen item once its tracking ends: opening it again at once can swallow the choice.
    if extras { usleep(800_000) }
    emit(["ok": true])
case "statusmenu":  // statusmenu PID [path]: opens the status item's menu, walks the (tab-separated) submenu path, emits the titles there, closes it
    let app = appElement()
    guard let bar = attribute(app, "AXExtrasMenuBar"), let item = children(bar as! AXUIElement).first else { fail("the app has no status item", code: 3) }
    _ = AXUIElementPerformAction(item, kAXPressAction as CFString)
    usleep(500_000)
    func menuOf(_ element: AXUIElement) -> AXUIElement? {
        if text(attribute(element, kAXRoleAttribute)) == "AXMenu" { return element }
        return children(element).first { text(attribute($0, kAXRoleAttribute)) == "AXMenu" }
    }
    func close() {
        for _ in 0..<5 {
            guard let root = menuOf(item) else { return }
            _ = AXUIElementPerformAction(root, kAXCancelAction as CFString)
            usleep(200_000)
            if (attribute(root, kAXVisibleChildrenAttribute) as? [AXUIElement])?.isEmpty ?? true { return }
        }
    }
    var menu = menuOf(item)
    let path = args.count > 2 ? args[2].split(separator: "\t").map(String.init).filter { !$0.isEmpty } : []
    for title in path {
        var hit: AXUIElement?
        let deadline = Date().addingTimeInterval(4)
        repeat {
            hit = menu.flatMap { m in children(m).first { text(attribute($0, kAXTitleAttribute)) == title } }
            if hit == nil { usleep(100_000) }
        } while hit == nil && Date() < deadline
        guard let hit else { close(); fail("no status menu item \(title)", code: 3) }
        _ = AXUIElementPerformAction(hit, kAXPressAction as CFString)
        usleep(300_000)
        menu = menuOf(hit)
    }
    if args.count > 3 {
        // statusmenu PID path OUT: also capture the open menu windows (the menu and its open submenus) with screencapture -l, one file each.
        usleep(400_000)
        let list = (CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]]) ?? []
        let pid = pid_t(args[1]) ?? 0
        let ids = list.filter { ($0[kCGWindowOwnerPID as String] as? Int32) == pid && (($0[kCGWindowLayer as String] as? Int) ?? 0) > 0 }
            .compactMap { $0[kCGWindowNumber as String] as? Int }
        var files: [String] = []
        for (index, id) in ids.enumerated() {
            let out = ids.count == 1 ? args[3] : args[3].replacingOccurrences(of: ".png", with: "-\(index).png")
            let task = Process()
            task.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
            task.arguments = ["-x", "-o", "-l", String(id), out]
            try? task.run()
            task.waitUntilExit()
            files.append(out)
        }
        let items = (menu.map(children) ?? []).map { text(attribute($0, kAXTitleAttribute)) ?? "" }
        let seen = list.filter { ($0[kCGWindowOwnerPID as String] as? Int32) == pid }.map { "\($0[kCGWindowLayer as String] ?? "?")/\($0[kCGWindowNumber as String] ?? "?")/\(($0[kCGWindowBounds as String] as? [String: Any]) ?? [:])" }
        close()
        emit(["items": items, "files": files, "windows": seen])
    }
    let items = (menu.map(children) ?? []).map { e -> [String: Any] in
        ["title": text(attribute(e, kAXTitleAttribute)) ?? "", "enabled": (attribute(e, kAXEnabledAttribute) as? Bool) ?? true,
         "submenu": menuOf(e) != nil]
    }
    close()
    emit(["items": items])
case "menukey":     // menukey PID Menu>Item: the item's key equivalent read without opening the menu (AXMenuItemCmdChar, AXMenuItemCmdModifiers)
    let app = appElement()
    guard args.count > 2, let bar = attribute(app, kAXMenuBarAttribute) else { fail("menukey PID Menu>Item", code: 3) }
    var current = bar as! AXUIElement
    var found: AXUIElement?
    for title in args[2].split(separator: ">").map({ String($0).trimmingCharacters(in: .whitespaces) }) {
        var stack = children(current)
        found = nil
        while let e = stack.popLast() {
            if text(attribute(e, kAXTitleAttribute)) == title { found = e; break }
            if text(attribute(e, kAXRoleAttribute)) == "AXMenu" { stack.append(contentsOf: children(e)) }
        }
        guard let hit = found else { fail("no menu item \(title) in \(args[2])", code: 3) }
        current = hit
    }
    let modifiers = (attribute(current, kAXMenuItemCmdModifiersAttribute) as? Int) ?? 0
    // kAXMenuItemModifier bits: 1 shift, 2 option, 4 control, 8 no command.
    var names: [String] = []
    if modifiers & 4 != 0 { names.append("ctrl") }
    if modifiers & 2 != 0 { names.append("option") }
    if modifiers & 1 != 0 { names.append("shift") }
    if modifiers & 8 == 0 { names.append("cmd") }
    emit(["key": text(attribute(current, kAXMenuItemCmdCharAttribute)) ?? "", "modifiers": names.joined(separator: " ")])
case "resize":
    let app = appElement()
    guard args.count > 3, let w = Double(args[2]), let h = Double(args[3]) else { fail("resize PID W H") }
    guard let window = roots(app).first(where: { text(attribute($0, kAXRoleAttribute)) == "AXWindow" }) else { fail("the app has no window", code: 3) }
    var size = CGSize(width: w, height: h)
    guard let value = AXValueCreate(.cgSize, &size) else { fail("resize: bad size") }
    let r = AXUIElementSetAttributeValue(window, kAXSizeAttribute as CFString, value)
    if r != .success { fail("resize failed: \(r.rawValue)", code: 4) }
    usleep(300_000)
    emit(describe(window))
case "windowid":
    guard args.count > 1, let pid = Int32(args[1]) else { fail("windowid PID") }
    let list = (CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as? [[String: Any]]) ?? []
    let ids = list.filter { ($0[kCGWindowOwnerPID as String] as? Int32) == pid && ($0[kCGWindowLayer as String] as? Int) == 0 }
        .compactMap { $0[kCGWindowNumber as String] as? Int }
    emit(["ids": ids])
case "showmenu":
    let app = appElement()
    let el = target(app)
    let r = AXUIElementPerformAction(el, "AXShowMenu" as CFString)
    // A SwiftUI context menu opens a modal tracking loop, so the call can time out (cannotComplete, -25204) with the menu open.
    let opened = waitForContextMenu(app)
    if r != .success && !(r == .cannotComplete && opened != nil) { fail("AXShowMenu on \(args[2]) failed: \(r.rawValue)", code: 4) }
    emit(["ok": true, "open": opened != nil])
case "menuitems":
    let app = appElement()
    guard let menu = waitForContextMenu(app, seconds: 1) else { emit(["open": false, "items": [Any]()]) }
    emit(["open": true, "items": menuItems(menu).map { describe($0) }])
case "pressmenu":
    let app = appElement()
    guard args.count > 2 else { fail("pressmenu PID TITLE") }
    guard var menu = waitForContextMenu(app) else { fail("no context menu is open", code: 3) }
    let titles = args[2].split(separator: ">").map { String($0).trimmingCharacters(in: .whitespaces) }
    for (index, title) in titles.enumerated() {
        guard let item = menuItems(menu).first(where: { text(attribute($0, kAXTitleAttribute)) == title }) else { fail("no context menu item \(title)", code: 3) }
        if (attribute(item, kAXEnabledAttribute) as? Bool) == false { fail("context menu item \(title) is disabled", code: 3) }
        let r = AXUIElementPerformAction(item, kAXPressAction as CFString)
        if r != .success { fail("press context menu \(title) failed: \(r.rawValue)", code: 4) }
        if index < titles.count - 1 {
            usleep(300_000)
            guard let sub = children(item).first(where: { text(attribute($0, kAXRoleAttribute)) == "AXMenu" }) else { fail("\(title) has no submenu", code: 3) }
            menu = sub
        }
    }
    emit(["ok": true])
case "cancelmenu":
    let app = appElement()
    guard let menu = openContextMenu(app) else { emit(["ok": true, "was_open": false]) }
    // The first AXCancel right after a SwiftUI menu opens is sometimes ignored: retry a few times.
    var closed = false
    for _ in 0..<5 where !closed {
        _ = AXUIElementPerformAction(openContextMenu(app) ?? menu, kAXCancelAction as CFString)
        usleep(250_000)
        closed = openContextMenu(app) == nil
    }
    emit(["ok": true, "was_open": true, "closed": closed])
case "press-label":
    let app = appElement()
    guard args.count > 2 else { fail("press-label PID LABEL") }
    var budget = 20000
    func byLabel(_ element: AXUIElement) -> AXUIElement? {
        budget -= 1
        if budget < 0 { return nil }
        for name in [kAXTitleAttribute, kAXDescriptionAttribute, kAXValueAttribute] where text(attribute(element, name)) == args[2] {
            var actions: CFArray?
            AXUIElementCopyActionNames(element, &actions)
            if ((actions as? [String]) ?? []).contains(kAXPressAction as String) { return element }
        }
        for child in children(element) { if let hit = byLabel(child) { return hit } }
        return nil
    }
    var hit: AXUIElement?
    for root in roots(app) { if let found = byLabel(root) { hit = found; break } }
    guard let hit else { fail("no pressable element labelled \(args[2])", code: 3) }
    let r = AXUIElementPerformAction(hit, kAXPressAction as CFString)
    if r != .success { fail("AXPress on label \(args[2]) failed: \(r.rawValue)", code: 4) }
    emit(["ok": true])
default:
    fail("unknown command \(command)")
}
