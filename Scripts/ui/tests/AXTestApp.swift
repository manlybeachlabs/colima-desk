// A tiny AppKit app with known accessibility ids, the target of the runner tests (Scripts/ui/tests/test_runners.py).
// A button "press-me" shows the label "pressed"; a text field "field"; a menu item "Test>Do It" shows "menu-done".
import AppKit

final class Delegate: NSObject, NSApplicationDelegate {
    var window: NSWindow!
    let status = NSTextField(labelWithString: "idle")
    let field = NSTextField(string: "")
    @objc func pressed() { let l = NSTextField(labelWithString: "pressed"); l.setAccessibilityIdentifier("pressed"); l.frame = NSRect(x: 20, y: 60, width: 200, height: 20); window.contentView!.addSubview(l) }
    @objc func menuDone() { let l = NSTextField(labelWithString: "menu-done"); l.setAccessibilityIdentifier("menu-done"); l.frame = NSRect(x: 20, y: 90, width: 200, height: 20); window.contentView!.addSubview(l) }
    // "flash-btn" shows "flash" for 0.3 s; "steady-btn" shows "steady" for good. "ctx-btn" has a context menu (Stop, Restart, More > Deeper).
    @objc func flashed() {
        let l = NSTextField(labelWithString: "flash"); l.setAccessibilityIdentifier("flash"); l.frame = NSRect(x: 20, y: 5, width: 100, height: 20); window.contentView!.addSubview(l)
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { l.removeFromSuperview() }
    }
    @objc func steadied() { let l = NSTextField(labelWithString: "steady"); l.setAccessibilityIdentifier("steady"); l.frame = NSRect(x: 130, y: 5, width: 100, height: 20); window.contentView!.addSubview(l) }
    @objc func ctxChosen(_ sender: NSMenuItem) { let l = NSTextField(labelWithString: "chose-\(sender.title)"); l.setAccessibilityIdentifier("chose-\(sender.title)"); l.frame = NSRect(x: 240, y: 5, width: 120, height: 20); window.contentView!.addSubview(l) }
    func applicationDidFinishLaunching(_ n: Notification) {
        window = NSWindow(contentRect: NSRect(x: 100, y: 100, width: 360, height: 200), styleMask: [.titled, .closable, .resizable], backing: .buffered, defer: false)
        window.title = "AX Test"
        let button = NSButton(title: "Press", target: self, action: #selector(pressed))
        button.setAccessibilityIdentifier("press-me"); button.frame = NSRect(x: 20, y: 140, width: 100, height: 30)
        field.setAccessibilityIdentifier("field"); field.frame = NSRect(x: 140, y: 140, width: 180, height: 24)
        status.setAccessibilityIdentifier("page-a"); status.frame = NSRect(x: 20, y: 110, width: 200, height: 20)
        let flash = NSButton(title: "Flash", target: self, action: #selector(flashed)); flash.setAccessibilityIdentifier("flash-btn"); flash.frame = NSRect(x: 20, y: 80, width: 80, height: 24)
        let steady = NSButton(title: "Steady", target: self, action: #selector(steadied)); steady.setAccessibilityIdentifier("steady-btn"); steady.frame = NSRect(x: 110, y: 80, width: 80, height: 24)
        let ctx = NSButton(title: "Row", target: nil, action: nil); ctx.setAccessibilityIdentifier("ctx-btn"); ctx.frame = NSRect(x: 200, y: 80, width: 80, height: 24)
        let ctxMenu = NSMenu(title: "ctx")
        for title in ["Stop", "Restart"] { let i = NSMenuItem(title: title, action: #selector(ctxChosen(_:)), keyEquivalent: ""); i.target = self; ctxMenu.addItem(i) }
        let more = NSMenuItem(title: "More", action: nil, keyEquivalent: ""); let sub = NSMenu(title: "More")
        let deeper = NSMenuItem(title: "Deeper", action: #selector(ctxChosen(_:)), keyEquivalent: ""); deeper.target = self; sub.addItem(deeper); more.submenu = sub; ctxMenu.addItem(more)
        ctx.menu = ctxMenu
        for v in [button, field, status, flash, steady, ctx] { window.contentView!.addSubview(v) }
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
