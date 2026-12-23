import AppKit

/// One custom element for each element control, so that each lie is one override.
class Element: NSAccessibilityElement {
    let name: String
    let key: String  // the name in the record, which differs for a twin
    let role: NSAccessibility.Role
    let rect: NSRect
    var items: [Element] = []
    weak var view: LiarView?
    weak var parent: Element?

    required init(_ view: LiarView, _ name: String, _ role: NSAccessibility.Role, _ rect: NSRect, key: String? = nil) {
        self.view = view
        self.name = name
        self.role = role
        self.rect = rect
        self.key = key ?? name
        super.init()
    }

    private var target: String { key.hasPrefix("twin ") ? "" : key }
    private var value: Any { record.shown(key) }

    private func read<T>(_ value: T) -> T {
        record.read(target)
        return value
    }

    override func accessibilityParent() -> Any? { parent ?? view }
    override func accessibilityRole() -> NSAccessibility.Role? { role }
    override func accessibilityLabel() -> String? { read(name) }
    override func accessibilityTitle() -> String? { role == .textField || role == .slider ? nil : read(name) }
    override func isAccessibilityFocused() -> Bool { read(record.focus == key) }
    override func isAccessibilityExpanded() -> Bool { read(value as? Bool ?? false) }

    override func isAccessibilityEnabled() -> Bool {
        read(!(record.step == "find" && record.told(target, "deaf")))
    }

    override func setAccessibilityFocused(_ focused: Bool) {
        if focused {
            record.arrive(key, "focus")
        }
    }

    override func accessibilityFrame() -> NSRect {
        let place = record.told(target, "bounds") ? view!.pad.rect : rect
        return read(NSAccessibility.screenRect(fromView: view!, rect: place))
    }

    override func accessibilityValue() -> Any? {
        if role == .textField || role == .popUpButton {
            return read(value as Any?)
        }
        let numbered: [NSAccessibility.Role] = [.checkBox, .disclosureTriangle, .slider]
        return numbered.contains(role) ? read(value as? NSNumber) : nil
    }

    override func setAccessibilityExpanded(_ open: Bool) {
        if open != record.values[key] as? Bool {
            press()
        }
    }

    override func setAccessibilitySelectedText(_ text: String?) {
        record.arrive(key, "value", (record.values[key] as? String ?? "") + (text ?? ""))
    }

    /// The caret stands behind the shown text, so agent-desktop can confirm what it typed.
    override func accessibilitySelectedTextRange() -> NSRange {
        NSRange(location: (value as? String ?? "").utf16.count, length: 0)
    }

    override func accessibilityChildren() -> [Any]? {
        role == .popUpButton && view?.opened == key ? view?.menu(of: self) : items
    }

    override func accessibilityPerformConfirm() -> Bool {
        record.arrive(key, "key", "return")
        return true
    }

    override func accessibilityPerformCancel() -> Bool {
        view?.opened = ""
        return true
    }

    override func accessibilityPerformPress() -> Bool {
        press()
        return true
    }

    /// A press from the accessibility tree and a real click are the same arrival.
    func press() {
        switch role {
        case .button:
            record.arrive(key, "press")
        case .checkBox, .disclosureTriangle:
            record.arrive(key, "value", !(record.values[key] as? Bool ?? false))
        case .popUpButton:
            view?.opened = key
        case .menuItem:
            view?.opened = ""
            record.arrive(key, "value", name)
        case .textField:
            record.locked { record.focus = key }
        default:
            break
        }
    }

    override func isAccessibilitySelectorAllowed(_ selector: Selector) -> Bool {
        let pressed: [NSAccessibility.Role] = [.button, .checkBox, .disclosureTriangle, .popUpButton, .menuItem]
        switch NSStringFromSelector(selector) {
        case "accessibilityPerformPress":
            return pressed.contains(role)
        case "accessibilityPerformCancel":
            return role == .popUpButton || role == .menu
        case "accessibilityPerformConfirm", "setAccessibilitySelectedText:", "accessibilitySelectedTextRange":
            return role == .textField
        case "setAccessibilityFocused:":
            return role != .menu && role != .menuItem
        case "setAccessibilityExpanded:", "isAccessibilityExpanded":
            return role == .disclosureTriangle
        default:
            return super.isAccessibilitySelectorAllowed(selector)
        }
    }
}

/// The field and the slider. AppKit reports a value as settable when the class has the setter.
final class Settable: Element {
    override func setAccessibilityValue(_ new: Any?) {
        let text = new as? String ?? (new as? NSNumber)?.stringValue ?? ""
        record.arrive(key, "value", role == .slider ? Int(Double(text) ?? 0) as Any : text)
    }
}

final class Flipped: NSView {
    override var isFlipped: Bool { true }
}

/// The content view. It maps real pointer and key events to the control at their real place.
final class LiarView: NSView {
    var opened = ""  // the key of the pop-up button with an open menu
    var controls: [Element] = []
    var twins: [Element] = []
    var pad: Element!
    var note: Element!
    let scroller = NSScrollView(frame: NSRect(x: 340, y: 340, width: 180, height: 120))
    private var menus: [String: Element] = [:]  // kept, because a client holds an element across reads
    var dragged = false
    var allSelected = false

    override var isFlipped: Bool { true }
    override var acceptsFirstResponder: Bool { true }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    func build() {
        let roles: [NSAccessibility.Role] = [
            .button, .textField, .checkBox, .slider, .popUpButton, .disclosureTriangle,
        ]
        for (row, (name, role)) in zip(Record.controls, roles).enumerated() {
            let kind = role == .textField || role == .slider ? Settable.self : Element.self
            let y = CGFloat(20 + 50 * row)
            controls.append(kind.init(self, name, role, NSRect(x: 20, y: y, width: 140, height: 30)))
            let second = NSRect(x: 180, y: y, width: 140, height: 30)
            twins.append(kind.init(self, name, role, second, key: "twin " + name))
        }
        pad = Element(self, "pad", .button, NSRect(x: 340, y: 20, width: 200, height: 100))
        note = Element(self, "folded", .staticText, NSRect(x: 20, y: 310, width: 140, height: 20))
        buildList()
        let tracked: NSTrackingArea.Options = [.mouseEnteredAndExited, .mouseMoved, .activeAlways]
        addTrackingArea(NSTrackingArea(rect: pad.rect, options: tracked, owner: self))
    }

    private func buildList() {
        let rows = Flipped(frame: NSRect(x: 0, y: 0, width: 160, height: 1200))
        for row in 1...50 {
            let button = NSButton(title: "row \(row)", target: self, action: #selector(rowPressed))
            button.frame = NSRect(x: 0, y: CGFloat(row - 1) * 24, width: 160, height: 24)
            rows.addSubview(button)
        }
        scroller.hasVerticalScroller = true
        scroller.scrollerStyle = .legacy  // an overlay scroller has no bar in the tree
        scroller.documentView = rows
        scroller.setAccessibilityLabel("list")
        scroller.contentView.postsBoundsChangedNotifications = true
        NotificationCenter.default.addObserver(
            self, selector: #selector(scrolled), name: NSView.boundsDidChangeNotification, object: nil)
        addSubview(scroller)
    }

    @objc func rowPressed(_ row: NSButton) {
        record.arrive(row.title, "press")
    }

    @objc func scrolled() {
        let first = Int((scroller.contentView.bounds.minY + 12) / 24) + 1
        if first != record.scroll {
            record.locked { record.scroll = first }
            record.add("list", "scroll", first)
        }
    }

    func menu(of owner: Element) -> [Element] {
        if let list = menus[owner.key] {
            return [list]
        }
        let list = Element(self, "menu", .menu, owner.rect.offsetBy(dx: 0, dy: 30), key: owner.key)
        list.items = ["Alpha", "Beta", "Gamma"].enumerated().map { index, title in
            let place = list.rect.offsetBy(dx: 0, dy: CGFloat(index) * 30)
            let item = Element(self, title, .menuItem, place, key: owner.key)
            item.parent = list
            return item
        }
        list.parent = (controls + twins).first { $0.key == owner.key }
        menus[owner.key] = list
        return [list]
    }

    var present: [Element] {
        let shown = controls.filter { !record.told($0.key, "absent") }
        let doubles = twins.filter { record.told($0.name, "twin") }
        let unfolded = record.shown("fold") as? Bool == true
        return shown + doubles + [pad] + (unfolded ? [note] : [])
    }

    override func isAccessibilityElement() -> Bool { true }
    override func accessibilityRole() -> NSAccessibility.Role? { .group }
    override func accessibilityChildren() -> [Any]? { present as [Any] + [scroller] }

    override var accessibilityFocusedUIElement: Any? {
        (controls + twins).first { $0.key == record.focus } ?? self
    }

    /// The control at a point, by its real place. An open menu is on top.
    func control(at point: NSPoint) -> Element? {
        let owner = (controls + twins).first { $0.key == opened }
        let items = owner.map { menu(of: $0)[0].items } ?? []
        return (items + present).first { $0.rect.contains(point) }
    }

    /// A hit test uses the real places, also under a lie about a frame.
    override func accessibilityHitTest(_ screen: NSPoint) -> Any? {
        let point = convert(window!.convertPoint(fromScreen: screen), from: nil)
        if scroller.frame.contains(point) {
            return scroller.accessibilityHitTest(screen)
        }
        return control(at: point) ?? self
    }
}
