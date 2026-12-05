// A tiny AppKit app with known accessibility ids, the target of the runner tests (Scripts/ui/tests/test_runners.py).
// A button "press-me" shows the label "pressed"; a text field "field"; a menu item "Test>Do It" shows "menu-done".
import AppKit

final class Delegate: NSObject, NSApplicationDelegate {
    var window: NSWindow!
    let status = NSTextField(labelWithString: "idle")
    let field = NSTextField(string: "")
    @objc func pressed() { let l = NSTextField(labelWithString: "pressed"); l.setAccessibilityIdentifier("pressed"); l.frame = NSRect(x: 20, y: 60, width: 200, height: 20); window.contentView!.addSubview(l) }
    @objc func menuDone() { let l = NSTextField(labelWithString: "menu-done"); l.setAccessibilityIdentifier("menu-done"); l.frame = NSRect(x: 20, y: 90, width: 200, height: 20); window.contentView!.addSubview(l) }
    func applicationDidFinishLaunching(_ n: Notification) {
        window = NSWindow(contentRect: NSRect(x: 100, y: 100, width: 360, height: 200), styleMask: [.titled, .closable], backing: .buffered, defer: false)
        window.title = "AX Test"
        let button = NSButton(title: "Press", target: self, action: #selector(pressed))
        button.setAccessibilityIdentifier("press-me"); button.frame = NSRect(x: 20, y: 140, width: 100, height: 30)
        field.setAccessibilityIdentifier("field"); field.frame = NSRect(x: 140, y: 140, width: 180, height: 24)
        status.setAccessibilityIdentifier("page-a"); status.frame = NSRect(x: 20, y: 110, width: 200, height: 20)
        for v in [button, field, status] { window.contentView!.addSubview(v) }
        let main = NSMenu(); let appItem = NSMenuItem(); main.addItem(appItem); let appMenu = NSMenu(); appItem.submenu = appMenu
        appMenu.addItem(withTitle: "Quit", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        let testItem = NSMenuItem(title: "Test", action: nil, keyEquivalent: ""); main.addItem(testItem)
        let testMenu = NSMenu(title: "Test"); testItem.submenu = testMenu
        let doIt = NSMenuItem(title: "Do It", action: #selector(menuDone), keyEquivalent: ""); doIt.target = self; testMenu.addItem(doIt)
        NSApp.mainMenu = main
        window.makeKeyAndOrderFront(nil)
    }
}
let app = NSApplication.shared
app.setActivationPolicy(.regular)
let delegate = Delegate()
app.delegate = delegate
app.run()
