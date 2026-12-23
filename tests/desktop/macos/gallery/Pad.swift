import AppKit
import SwiftUI

/// A focusable area that records the keys, clicks and wheel events it gets.
struct Pad: NSViewRepresentable {
    let model: Model
    let focused: Bool  // a value, so that SwiftUI updates the view when it changes

    func makeNSView(context: Context) -> PadView {
        let view = PadView(frame: NSRect(x: 0, y: 0, width: 200, height: 100))
        view.model = model
        view.setAccessibilityElement(true)
        view.setAccessibilityRole(.group)
        view.setAccessibilityLabel("pad")
        return view
    }

    func updateNSView(_ view: PadView, context: Context) {
        if focused { view.window?.makeFirstResponder(view) }
    }
}

final class PadView: NSView {
    weak var model: Model?

    override var acceptsFirstResponder: Bool { true }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override var intrinsicContentSize: NSSize { NSSize(width: 200, height: 100) }

    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        layer?.backgroundColor = NSColor.gray.cgColor
    }

    required init?(coder: NSCoder) {
        fatalError("PadView is made in code only")
    }

    override func keyDown(with event: NSEvent) {
        record("key", keyName(event), event)
    }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        // Take cmd combos only while this view has the keyboard.
        guard window?.firstResponder === self else { return false }
        record("key", keyName(event), event)
        return true
    }

    override func mouseDown(with event: NSEvent) { record("click", "left", event) }
    override func rightMouseDown(with event: NSEvent) { record("click", "right", event) }
    override func otherMouseDown(with event: NSEvent) { record("click", "middle", event) }

    override func scrollWheel(with event: NSEvent) {
        record("wheel", "\(Int(event.scrollingDeltaX.rounded())),\(Int(event.scrollingDeltaY.rounded()))", event)
    }

    /// The value starts with the held modifiers, in the order ctrl, alt, shift, cmd.
    private func record(_ kind: String, _ value: String, _ event: NSEvent) {
        let names: [(NSEvent.ModifierFlags, String)] = [
            (.control, "ctrl"), (.option, "alt"), (.shift, "shift"), (.command, "cmd"),
        ]
        let held = names.filter { event.modifierFlags.contains($0.0) }.map { $0.1 }
        model?.act("pad", kind, (held + [value]).joined(separator: "+"))
    }

    private func keyName(_ event: NSEvent) -> String {
        let names: [UInt16: String] = [
            36: "return", 76: "return", 53: "escape", 48: "tab", 49: "space", 51: "delete",
            126: "up", 125: "down", 123: "left", 124: "right",
            122: "f1", 120: "f2", 99: "f3", 118: "f4", 96: "f5", 97: "f6",
            98: "f7", 100: "f8", 101: "f9", 109: "f10", 103: "f11", 111: "f12",
        ]
        return names[event.keyCode] ?? (event.charactersIgnoringModifiers ?? "").lowercased()
    }
}
