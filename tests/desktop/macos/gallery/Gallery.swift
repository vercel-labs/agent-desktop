import AppKit
import SwiftUI

private let model = Model()
private var gallery: Gallery!
/// The context menu of `push`. The controls attach it, and `open menu` shows it.
func pushMenu() -> NSMenu { gallery.contextMenu }
/// What `opener` does: it shows the sheet, and records nothing itself.
func openSheet() { gallery.show("sheet") }

private func emit(_ object: [String: Any]) {
    let data = try! JSONSerialization.data(withJSONObject: object, options: [.sortedKeys])
    FileHandle.standardOutput.write(data + Data("\n".utf8))
}

/// Runs on the UI thread. Only a timer also runs while the block that opened an alert still runs.
private func post(_ work: @escaping () -> Void) {
    let timer = Timer(timeInterval: 0, repeats: false) { _ in work() }
    for mode in [RunLoop.Mode.common, .eventTracking, .modalPanel] {
        CFRunLoopAddTimer(CFRunLoopGetMain(), timer, CFRunLoopMode(mode.rawValue as CFString))
    }
    CFRunLoopWakeUp(CFRunLoopGetMain())
}
private func ui<T>(_ work: @escaping () -> T) -> T {
    let done = DispatchSemaphore(value: 0)
    var result: T!
    post { result = work(); done.signal() }
    done.wait()
    return result
}
private func wait(until condition: @escaping () -> Bool) {
    let end = Date() + 3
    while !ui(condition) && Date() < end { usleep(20_000) }
}

/// The window, its surfaces, and the requests of the runner.
final class Gallery: NSObject, NSToolbarDelegate, NSMenuDelegate, NSWindowDelegate {
    private static let controls = [
        "push", "check", "one", "two", "tab one", "tab two", "stepper", "slider", "choice", "field", "secret", "notes",
        "link", "branch", "items", "fold", "off", "late", "source", "target", "tool", "menu item",
        "opener", "pad", "wide", "swatch", "tray",
    ]
    private static let surfaces = ["sheet", "alert", "popover", "menu", "twin", "cover"]
    let contextMenu = NSMenu()
    private var window: NSWindow!, sheet: NSWindow!, twin: NSWindow!, cover: NSWindow!
    private var tray: NSStatusItem!, alert: NSAlert?
    private var quiet = false  // true while a request changes the windows itself
    private let popover = NSPopover(), trayMenu = NSMenu()
    private var menuShown = false, menuAsked = false  // `menuAsked` is true while `open menu` shows the menu
    private var pending = 0
    private var top: CGFloat { NSScreen.screens[0].frame.maxY }
    private var home: NSRect { NSRect(x: 80, y: top - 680, width: 900, height: 600) }
    private func button(_ name: String) -> NSButton { .init(title: name, target: self, action: #selector(pressed(_:))) }
    @objc private func pressed(_ sender: NSButton) {
        model.act(sender.title, "press")
        if sender.title == "sheet ok" { window.endSheet(sheet) }
    }
    @objc private func chosen(_ sender: NSMenuItem) { model.act(sender.title, "press") }
    private func item(_ name: String) -> NSMenuItem {
        let item = NSMenuItem(title: name, action: #selector(chosen(_:)), keyEquivalent: "")
        item.target = self
        return item
    }
    /// A small window, which holds one button if it gets a name.
    private func panel(_ name: String?, _ style: NSWindow.StyleMask) -> NSWindow {
        let panel = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 260, height: 120), styleMask: style,
                             backing: .buffered, defer: false)
        panel.isReleasedWhenClosed = false
        for ok in name.map({ [button($0)] }) ?? [] {
            ok.frame = NSRect(x: 70, y: 44, width: 120, height: 32)
            panel.contentView!.addSubview(ok)
        }
        return panel
    }
    func build() {
        window = panel(nil, [.titled, .closable, .miniaturizable, .resizable])
        window.title = "Gallery"
        let toolbar = NSToolbar(identifier: "gallery")
        toolbar.delegate = self  // before the window gets the toolbar, which asks for the items at once
        window.toolbar = toolbar
        contextMenu.addItem(item("menu ok"))
        contextMenu.delegate = self
        let bar = NSMenu()
        let edit = [("Copy", "copy:", "c"), ("Paste", "paste:", "v"), ("Select All", "selectAll:", "a")].map {
            NSMenuItem(title: $0.0, action: Selector($0.1), keyEquivalent: $0.2)
        }
        for (title, entries) in [("Gallery", []), ("Edit", edit), ("Actions", [item("menu item")])] {
            let top = NSMenuItem(title: title, action: nil, keyEquivalent: "")
            top.submenu = NSMenu(title: title)
            top.submenu!.items = entries
            bar.addItem(top)
        }
        NSApp.mainMenu = bar
        sheet = panel("sheet ok", [.titled])
        twin = panel("twin ok", [.titled, .closable])
        twin.title = window.title
        popover.contentViewController = NSViewController()
        popover.contentViewController!.view = panel("popover ok", [.titled]).contentView!
        popover.animates = false
        cover = panel("cover ok", .borderless)
        cover.level = .floating
        tray = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
        tray.button!.title = "tray"
        trayMenu.addItem(item("tray item"))
        (tray.menu, window.delegate, twin.delegate) = (trayMenu, self, self)
        NotificationCenter.default.addObserver(self, selector: #selector(opened(_:)),
                                               name: NSMenu.didBeginTrackingNotification, object: nil)
        fill()
        window.orderFrontRegardless()
    }
    /// A new view tree also drops the scroll position and each view state.
    private func fill() {
        let host = NSHostingView(rootView: ControlsView(model: model))
        host.sceneBridgingOptions = []  // else SwiftUI takes over the AppKit toolbar, and stops the app
        window.contentView = host
        window.setFrame(home, display: true)
    }
    func toolbarDefaultItemIdentifiers(_ bar: NSToolbar) -> [NSToolbarItem.Identifier] { [.init("tool")] }
    func toolbarAllowedItemIdentifiers(_ bar: NSToolbar) -> [NSToolbarItem.Identifier] { [.init("tool")] }
    func toolbar(_ bar: NSToolbar, itemForItemIdentifier id: NSToolbarItem.Identifier,
                 willBeInsertedIntoToolbar flag: Bool) -> NSToolbarItem? {
        let item = NSToolbarItem(itemIdentifier: id)
        item.view = button(id.rawValue)
        return item
    }
    func windowDidBecomeKey(_ note: Notification) {
        if !quiet { model.act(note.object as? NSWindow === twin ? "twin" : "window", "focus") }
    }
    /// Not `menuWillOpen`, which also runs when someone only reads the tree.
    @objc private func opened(_ note: Notification) {
        if note.object as? NSMenu === trayMenu { return model.act("tray", "press") }
        guard note.object as? NSMenu === contextMenu else { return }
        if !menuAsked { model.act("menu", "open") }
        menuShown = true
    }
    func menuDidClose(_ menu: NSMenu) { (menuShown, menuAsked) = (false, false) }
    private func isUp(_ surface: String) -> Bool {
        switch surface {
        case "sheet": return window.attachedSheet === sheet
        case "alert": return alert?.window.isVisible == true
        case "popover": return popover.isShown
        case "menu": return menuShown
        case "cover": return cover.isVisible
        default: return twin.isVisible
        }
    }
    /// An alert and a menu block until they close, so the caller must not wait for this.
    func show(_ surface: String) {
        guard !isUp(surface) else { return }
        let view = window.contentView!
        switch surface {
        case "sheet":
            window.beginSheet(sheet)
        case "alert":
            let alert = NSAlert()
            (alert.messageText, self.alert) = ("alert", alert)
            alert.addButton(withTitle: "alert ok")
            if alert.runModal() == .alertFirstButtonReturn { model.act("alert ok", "press") }
            alert.window.orderOut(nil)
            self.alert = nil
        case "popover":
            popover.show(relativeTo: NSRect(x: view.bounds.midX, y: view.bounds.midY, width: 1, height: 1),
                         of: view, preferredEdge: .maxY)
        case "menu":
            menuAsked = true
            contextMenu.popUp(positioning: nil, at: NSPoint(x: view.bounds.midX, y: view.bounds.midY), in: view)
        case "cover":
            guard let push = find("push", in: view) else { return }
            cover.setFrame(window.convertToScreen(push.convert(push.bounds, to: nil)), display: true)
            cover.contentView!.subviews[0].frame = cover.contentView!.bounds
            cover.orderFrontRegardless()
        default:
            twin.setFrameOrigin(NSPoint(x: home.maxX - 280, y: home.minY + 20))
            twin.orderFrontRegardless()
        }
    }
    private func find(_ title: String, in view: NSView) -> NSButton? {
        if let button = view as? NSButton, button.title == title { return button }
        return view.subviews.lazy.compactMap { self.find(title, in: $0) }.first
    }
    private func hide(_ surface: String) {
        guard isUp(surface) else { return }
        switch surface {
        case "sheet": window.endSheet(sheet)
        case "alert":
            NSApp.stopModal()  // the modal loop sees this only after an event
            NSApp.postEvent(.otherEvent(with: .applicationDefined, location: .zero, modifierFlags: [], timestamp: 0,
                                        windowNumber: 0, context: nil, subtype: 0, data1: 0, data2: 0)!, atStart: true)
        case "popover": popover.close()
        case "menu": contextMenu.cancelTracking()
        case "cover": cover.orderOut(nil)
        default: twin.orderOut(nil)
        }
    }
    private func reset() {
        ui { self.trayMenu.cancelTracking() }
        for surface in Gallery.surfaces {
            ui { self.hide(surface) }
            wait { !self.isUp(surface) }
        }
        ui {
            (model.values, model.lateShown, model.lateEnabled, model.focus) = (Model.start, false, true, "")
            self.window.deminiaturize(nil)
        }
        wait { !self.window.isMiniaturized }
        ui {
            self.fill()
            // The previous app is in front again, so that a stolen focus can show.
            if NSApp.isActive { NSApp.hide(nil); NSApp.unhideWithoutActivation() }
            self.window.orderFrontRegardless()
        }
        wait { !NSApp.isActive && self.window.frame == self.home }
        usleep(100_000)  // the new views can report their start values late
        ui { model.effects = [] }
    }
    private func set(_ text: String) -> Bool {
        let parts = text.split(separator: " ", maxSplits: 1).map(String.init)
        let (head, tail) = (parts.first ?? "", parts.count > 1 ? parts[1] : "")
        switch head {
        case "focus" where Gallery.controls.contains(tail): model.focus = tail
        case "late" where ["shown", "hidden"].contains(tail): model.lateShown = tail == "shown"
        case "late" where ["enabled", "disabled"].contains(tail): model.lateEnabled = tail == "enabled"
        case "window" where tail == "hidden": window.orderOut(nil)
        case "window" where tail == "web": window.contentView = WebPage(model)
        case "window" where tail == "front":
            NSApp.activate(ignoringOtherApps: true)
            window.makeKeyAndOrderFront(nil)
        default:
            guard let start = Model.start[head] else { return false }
            let value: Any? = start is Bool ? tail == "true" : start is Int ? Int(tail) as Any? : tail as Any?
            guard let value else { return false }
            model.values[head] = value
        }
        return true
    }
    private func state() -> [String: Any] {
        ui {
            let frame = self.window.frame
            let window: [String: Any] = [
                "x": Int(frame.minX), "y": Int(self.top - frame.maxY),
                "width": Int(frame.width), "height": Int(frame.height), "minimized": self.window.isMiniaturized,
            ]
            return ["pending": self.pending, "effects": model.effects, "values": model.values, "window": window]
        }
    }
    /// Does one request. False for an unknown one.
    private func run(_ line: String) -> Bool {
        let changes = ["reset", "set", "open", "close"].contains(line.prefix { $0 != " " })
        if changes { ui { self.quiet = true } }
        // Before the flag falls, the views draw and late window notifications arrive.
        defer { if changes { usleep(100_000); ui { self.quiet = false } } }
        let words = line.split(separator: " ", maxSplits: 1).map(String.init)
        let (verb, rest) = (words.first ?? "", words.count > 1 ? words[1] : "")
        switch verb {
        case "state": break
        case "reset": reset()
        case "set":
            let known = ui { self.set(rest) }
            if rest == "window front" { wait { self.window.isKeyWindow } }
            return known
        case "open" where Gallery.surfaces.contains(rest):
            post { self.show(rest) }
            wait { self.isUp(rest) }
        case "close" where Gallery.surfaces.contains(rest):
            ui { self.hide(rest) }
            wait { !self.isUp(rest) }
        case "later":
            let parts = rest.split(separator: " ", maxSplits: 1).map(String.init)
            guard parts.count == 2, let delay = Int(parts[0]) else { return false }
            ui { self.pending += 1 }
            DispatchQueue.global().asyncAfter(deadline: .now() + .milliseconds(delay)) {
                _ = self.run(parts[1])
                ui { self.pending -= 1 }
            }
        default: return false
        }
        return true
    }
    /// Runs on the stdin thread.
    func serve() {
        emit(["ready": true, "app": "Gallery", "pid": getpid(),
              "controls": Gallery.controls, "surfaces": Gallery.surfaces])
        while let line = readLine() {
            emit(run(line) ? state() : ["error": "unknown request: " + line])
        }
        exit(0)
    }
}

@main
enum Main {
    static func main() {
        let app = WebApplication.shared
        app.setActivationPolicy(.regular)
        gallery = Gallery()
        gallery.build()
        post { Thread.detachNewThread { gallery.serve() } }
        app.run()
    }
}
