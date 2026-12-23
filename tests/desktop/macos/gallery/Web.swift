import AppKit

/// After `set window web`, the app acts like an Electron app: its window stays empty until a client sets the
/// attribute AXManualAccessibility of the application. A reset ends this, because the window gets new content.
final class WebApplication: NSApplication {
    private static let manual = NSAccessibility.Attribute(rawValue: "AXManualAccessibility")
    private var page: WebPage? { windows.lazy.compactMap { $0.contentView as? WebPage }.first }

    override func accessibilityAttributeNames() -> [NSAccessibility.Attribute] {
        super.accessibilityAttributeNames() + (page == nil ? [] : [Self.manual])
    }

    override func accessibilityIsAttributeSettable(_ name: NSAccessibility.Attribute) -> Bool {
        name == Self.manual ? page != nil : super.accessibilityIsAttributeSettable(name)
    }

    override func accessibilityAttributeValue(_ name: NSAccessibility.Attribute) -> Any? {
        name == Self.manual ? page?.active : super.accessibilityAttributeValue(name)
    }

    override func accessibilitySetValue(_ value: Any?, forAttribute name: NSAccessibility.Attribute) {
        guard name == Self.manual else { return super.accessibilitySetValue(value, forAttribute: name) }
        page?.active = value as? Bool ?? false
    }
}

final class WebPage: NSView {
    var active = false {
        didSet {
            guard active, !oldValue else { return }
            model.act("window", "renderer", true)
            DispatchQueue.main.asyncAfter(deadline: .now() + .milliseconds(300)) { [self] in
                let area = NSView(frame: bounds)
                area.setAccessibilityElement(true)
                area.setAccessibilityRole(.init(rawValue: "AXWebArea"))
                area.setAccessibilityLabel("web")
                addSubview(area)
            }
        }
    }
    private let model: Model

    init(_ model: Model) {
        self.model = model
        super.init(frame: .zero)
    }

    required init?(coder: NSCoder) {
        fatalError("WebPage is made in code only")
    }
}
