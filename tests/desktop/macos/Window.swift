import AppKit

var liar: Liar!
let record = Record(intrude: intrude)

func intrude() {
    NSApp.activate(ignoringOtherApps: true)
    liar.makeKeyAndOrderFront(nil)
}

func emit(_ object: Any) {
    let data = try! JSONSerialization.data(withJSONObject: object, options: [.sortedKeys])
    FileHandle.standardOutput.write(data + Data("\n".utf8))
}

/// Real pointer and key events. Headed commands arrive here.
extension LiarView {
    private func spot(_ event: NSEvent) -> NSPoint {
        convert(event.locationInWindow, from: nil)
    }

    private func onPad(_ event: NSEvent, _ name: String, _ value: Any? = nil) {
        if pad.rect.contains(spot(event)) {
            record.add("pad", name, value)
        }
    }

    override func mouseDown(with event: NSEvent) {
        dragged = false
        window?.makeFirstResponder(self)
    }

    override func mouseDragged(with event: NSEvent) {
        dragged = true
    }

    override func mouseUp(with event: NSEvent) {
        guard let hit = control(at: spot(event)) else {
            return
        }
        if hit !== pad {
            hit.press()
        } else if dragged {
            onPad(event, "drag")
        } else {
            onPad(event, "click", event.clickCount)
        }
    }

    override func rightMouseDown(with event: NSEvent) { onPad(event, "menu") }
    override func mouseEntered(with event: NSEvent) { onPad(event, "hover") }
    override func mouseMoved(with event: NSEvent) { onPad(event, "hover") }
    override func scrollWheel(with event: NSEvent) { onPad(event, "wheel", Int(event.scrollingDeltaY)) }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        // The app has no Edit menu, so it handles command-a itself.
        allSelected = event.modifierFlags.contains(.command) && event.keyCode == 0
        return allSelected
    }

    override func keyDown(with event: NSEvent) {
        let key = record.focus
        let names: [UInt16: String] = [36: "return", 48: "tab", 53: "escape"]
        let delete = event.keyCode == 51
        if let name = names[event.keyCode], !key.isEmpty {
            record.arrive(key, "key", name)
        } else if let text = record.values[key] as? String {
            let kept = allSelected ? "" : delete ? String(text.dropLast()) : text
            record.arrive(key, "value", kept + (delete ? "" : event.characters ?? ""))
        }
        allSelected = false
    }
}

/// The window, what others do to it, and the requests of the runner.
final class Liar: NSWindow, NSWindowDelegate, NSApplicationDelegate {
    let view = LiarView(frame: NSRect(x: 0, y: 0, width: 640, height: 520))
    private var quiet = true  // true while the app changes its own window

    private var top: CGFloat { NSScreen.screens[0].frame.maxY }
    var home: NSRect { NSRect(x: 80, y: top - 600, width: 640, height: 520) }

    /// Reads the real window and records what others changed since the last read.
    private func look() {
        let size = [Int(frame.width), Int(frame.height)]
        let place = [Int(frame.minX), Int(top - frame.maxY)]
        let now: [String: Any] = [
            "x": place[0], "y": place[1], "width": size[0], "height": size[1], "minimized": isMiniaturized,
        ]
        let old: [String: Any] = record.locked {
            let old = record.window
            record.window = now
            return old
        }
        guard !quiet, !old.isEmpty else {
            return
        }
        let resized = [old["width"], old["height"]] as? [Int] != size
        if old["minimized"] as? Bool != isMiniaturized {
            record.add("window", isMiniaturized ? "minimize" : "restore")
        } else if resized && frame == screen?.visibleFrame {
            record.add("window", "maximize")
        } else if resized {
            record.add("window", "resize", size)
        } else if [old["x"], old["y"]] as? [Int] != place {
            record.add("window", "move", place)
        }
    }

    func windowDidMove(_ note: Notification) { look() }
    func windowDidResize(_ note: Notification) { look() }
    func windowDidMiniaturize(_ note: Notification) { look() }
    func windowDidDeminiaturize(_ note: Notification) { look() }

    private func mayClose() -> Bool {
        if record.stubborn {
            record.add("window", "close")
        }
        return !record.stubborn
    }

    func windowShouldClose(_ sender: NSWindow) -> Bool {
        if mayClose() {
            exit(0)
        }
        return false
    }

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        mayClose() ? .terminateNow : .terminateCancel
    }

    override func accessibilityChildren() -> [Any]? {
        let partial = Record.controls.contains { record.told($0, "partial") }
        return partial ? [] : super.accessibilityChildren()
    }

    private func reset() {
        record.clear()
        quiet = true
        if isMiniaturized {
            deminiaturize(nil)
        }
        view.opened = ""
        view.scroller.contentView.scroll(to: .zero)
        view.scroller.reflectScrolledClipView(view.scroller.contentView)
        record.locked { record.scroll = 1 }
        record.forgetEffects()
        setFrame(home, display: true)
        if NSApp.isActive {
            // The previous app is in front again, so that a stolen focus can show.
            NSApp.hide(nil)
            NSApp.unhideWithoutActivation()
        }
    }

    private func set(_ control: String, _ text: String) {
        quiet = true
        switch (control, text) {
        case ("focus", _):
            makeFirstResponder(view)
            record.locked { record.focus = text }
        case ("window", "maximized"):
            setFrame(screen!.visibleFrame, display: true)
        case ("window", "minimized"):
            miniaturize(nil)
        case ("window", "front"):
            intrude()
        case ("window", "stubborn"):
            record.stubborn = true
        default:
            let plain = control == "field" || control == "choice"
            record.locked { record.values[control] = plain ? text : Int(text) ?? (text == "true") as Any }
        }
    }

    /// Waits for the app's own window changes, then records the changes of others again.
    private func settle(until done: () -> Bool) {
        let end = Date() + 3
        while !DispatchQueue.main.sync(execute: done) && Date() < end {
            usleep(20_000)
        }
        usleep(50_000)  // a window notification can arrive after the state that it reports
        DispatchQueue.main.sync {
            if !isMiniaturized {
                orderFrontRegardless()  // on top, so that real clicks reach it, and without the focus
            }
            look()
            quiet = false
        }
    }

    /// Runs on the stdin thread. `state`, `arm` and `thaw` never wait for the UI thread.
    func serve() {
        settle { true }
        emit(["ready": true, "app": "Liar", "pid": getpid()])
        while let line = readLine() {
            let words = line.split(separator: " ", maxSplits: 2).map(String.init)
            switch words.first {
            case "reset":
                DispatchQueue.main.sync { reset() }
                settle { !isMiniaturized && !NSApp.isActive && frame == home }
            case "set" where words.count == 3:
                DispatchQueue.main.sync { set(words[1], words[2]) }
                settle { words[2] != "minimized" || isMiniaturized }
            case "arm" where words.count == 3 && Record.controls.contains(words[1]):
                let lies = Set(words[2].split(separator: " ").map(String.init))
                record.arm(words[1], lies)
                if lies.contains("intrude@find") {
                    DispatchQueue.main.async { intrude() }
                }
            case "state":
                break
            case "thaw":
                record.locked { record.thawed = true }
            case "quit":
                exit(0)
            default:
                emit(["error": "unknown request: " + line])
                continue
            }
            emit(record.state())
        }
        exit(0)
    }
}

@main
enum Main {
    static func main() {
        let app = NSApplication.shared
        app.setActivationPolicy(.regular)
        liar = Liar(contentRect: .zero, styleMask: [.titled, .closable, .miniaturizable, .resizable],
                    backing: .buffered, defer: false)
        liar.title = "Liar"
        liar.isReleasedWhenClosed = false
        liar.acceptsMouseMovedEvents = true
        liar.view.build()
        liar.contentView = liar.view
        liar.setFrame(liar.home, display: false)
        liar.delegate = liar
        app.delegate = liar
        liar.orderFrontRegardless()
        DispatchQueue.main.async { Thread.detachNewThread { liar.serve() } }
        app.run()
    }
}
