import AppKit
import SwiftUI

/// Every control of the window, except the toolbar and the menu bar.
struct ControlsView: View {
    @ObservedObject var model: Model
    @FocusState private var focused: String?
    /// Some controls write their own value back, and that is not a change from outside.
    private func changed<T: Equatable>(_ control: String) -> Binding<T> {
        let binding: Binding<T> = model.binding(control)
        return Binding(get: { binding.wrappedValue },
                       set: { if $0 != binding.wrappedValue { binding.wrappedValue = $0 } })
    }
    var body: some View {
        HStack(alignment: .top, spacing: 30) {
            VStack(alignment: .leading, spacing: 14) {
                buttons
                choices
            }
            .frame(width: 260, alignment: .leading)
            VStack(alignment: .leading, spacing: 14) {
                texts
                drag
            }
            .frame(width: 260, alignment: .leading)
            VStack(alignment: .leading, spacing: 14) { collections }
                .frame(width: 260, alignment: .leading)
        }
        .padding(20)
        .frame(width: 900, alignment: .topLeading)
        .frame(maxHeight: .infinity, alignment: .top)
        .environment(\.openURL, OpenURLAction { _ in
            model.act("link", "press")
            return .handled
        })
        .onReceive(model.$focus) { name in
            DispatchQueue.main.async { focused = name.isEmpty ? nil : name }
        }
    }
    @ViewBuilder private var buttons: some View {
        PushButton(model: model).fixedSize()
        HStack { Button("off") { model.act("off", "press") }.disabled(true) }.accessibilityElement(children: .contain)
        if model.lateShown {
            Button("late") { model.act("late", "press") }.disabled(!model.lateEnabled)
        }
        Link("link", destination: URL(string: "https://example.com/gallery")!)
        Button("opener") {
            model.act("opener", "press")
            openSheet()
        }
    }
    @ViewBuilder private var choices: some View {
        Toggle("check", isOn: changed("check"))
        Picker("radio", selection: changed("radio") as Binding<String>) {
            Text("one").tag("one")
            Text("two").tag("two")
        }
        .pickerStyle(.radioGroup)
        Tabs(model: model).frame(height: 90)
        HStack {
            Text("stepper \(model.values["stepper"] as! Int)")
            NumberControl.stepper(model).fixedSize()
        }
        NumberControl.slider(model).frame(width: 220, height: 24)
        Picker("choice", selection: changed("choice") as Binding<String>) {
            ForEach(["Alpha", "Beta", "Gamma"], id: \.self) { Text($0).tag($0) }
        }
    }
    @ViewBuilder private var texts: some View {
        TextField("field", text: changed("field"), prompt: Text("type here"))
            .focused($focused, equals: "field")
            .onSubmit { model.act("field", "key", "return") }
            .accessibilityLabel("field")
        SecureField("secret", text: changed("secret"))
            .focused($focused, equals: "secret")
            .accessibilityLabel("secret")
        TextEditor(text: changed("notes"))
            .focused($focused, equals: "notes")
            .frame(height: 80)
            .border(Color.gray)
            .accessibilityLabel("notes")
        Pad(model: model, focused: model.focus == "pad").frame(width: 200, height: 100)
    }
    @ViewBuilder private var drag: some View {
        Text("source")
            .padding(10)
            .background(Color.blue.opacity(0.2))
            .onDrag { NSItemProvider(object: "source" as NSString) }
        Text("target")
            .frame(width: 200, height: 60)
            .border(Color.gray)
            .contentShape(Rectangle())
            .onDrop(of: ["public.text"], isTargeted: nil) { providers in
                _ = providers.first?.loadObject(ofClass: NSString.self) { text, _ in
                    guard text as? String == "source" else { return }
                    DispatchQueue.main.async { model.act("target", "drop", "source") }
                }
                return true
            }
    }
    @ViewBuilder private var collections: some View {
        List {
            DisclosureGroup("branch", isExpanded: changed("branch")) { Text("leaf") }
        }
        .frame(height: 80)
        ItemList(model: model).frame(height: 150)
        DisclosureGroup("fold", isExpanded: changed("fold")) { Text("folded") }
        WideArea(model: model).frame(width: 260, height: 44)
        Color(.sRGB, red: 200 / 255, green: 30 / 255, blue: 200 / 255).frame(width: 60, height: 40)
    }
}

/// An AppKit button, because the other code gives it a context menu.
private struct PushButton: NSViewRepresentable {
    let model: Model
    final class Coordinator: NSObject {
        let model: Model
        init(_ model: Model) { self.model = model }
        @objc func pressed() { model.act("push", "press") }
    }
    func makeCoordinator() -> Coordinator { Coordinator(model) }
    func makeNSView(context: Context) -> NSButton {
        let button = NSButton(title: "push", target: context.coordinator, action: #selector(Coordinator.pressed))
        button.menu = pushMenu()
        button.setAccessibilityLabel("pushes once")
        button.setAccessibilityIdentifier("push-id")
        return button
    }
    func updateNSView(_ button: NSButton, context: Context) {}
}

/// An AppKit tab view, because a SwiftUI one can move its tabs into the toolbar of the window.
private struct Tabs: NSViewRepresentable {
    @ObservedObject var model: Model
    final class Coordinator: NSObject, NSTabViewDelegate {
        let model: Model
        init(_ model: Model) { self.model = model }
        func tabView(_ tabView: NSTabView, didSelect item: NSTabViewItem?) {
            guard let name = item?.label, name != model.values["tabs"] as! String else { return }
            model.act("tabs", "value", name)
        }
    }
    func makeCoordinator() -> Coordinator { Coordinator(model) }
    func makeNSView(context: Context) -> NSTabView {
        let tabs = NSTabView()
        for (name, text) in [("tab one", "page one"), ("tab two", "page two")] {
            let item = NSTabViewItem(identifier: name)
            item.label = name
            item.view = NSTextField(labelWithString: text)
            tabs.addTabViewItem(item)
        }
        tabs.delegate = context.coordinator
        return tabs
    }
    func updateNSView(_ tabs: NSTabView, context: Context) {
        let name = model.values["tabs"] as! String
        if tabs.selectedTabViewItem?.label != name { tabs.selectTabViewItem(withIdentifier: name) }
    }
}

/// An AppKit slider or stepper, which SwiftUI ones cannot replace: they take no new value from outside.
private struct NumberControl: NSViewRepresentable {
    @ObservedObject var model: Model
    let control: String
    let view: NSControl
    final class Coordinator: NSObject {
        let model: Model
        let control: String
        init(_ model: Model, _ control: String) { (self.model, self.control) = (model, control) }
        @objc func changed(_ sender: NSControl) {
            let value = Int(sender.doubleValue.rounded())
            if value != model.values[control] as! Int { model.act(control, "value", value) }
        }
    }
    func makeCoordinator() -> Coordinator { Coordinator(model, control) }
    func makeNSView(context: Context) -> NSControl {
        view.target = context.coordinator
        view.action = #selector(Coordinator.changed(_:))
        view.setAccessibilityLabel(control)
        return view
    }
    func updateNSView(_ view: NSControl, context: Context) {
        view.integerValue = model.values[control] as! Int
    }
    static func slider(_ model: Model) -> NumberControl {
        NumberControl(model: model, control: "slider",
                      view: NSSlider(value: 0, minValue: 0, maxValue: 100, target: nil, action: nil))
    }
    static func stepper(_ model: Model) -> NumberControl {
        let stepper = NSStepper()
        (stepper.minValue, stepper.maxValue, stepper.valueWraps) = (0, 10, false)
        return NumberControl(model: model, control: "stepper", view: stepper)
    }
}

/// An AppKit table, which tells its selection and its first visible row.
private struct ItemList: NSViewRepresentable {
    @ObservedObject var model: Model
    final class Coordinator: NSObject, NSTableViewDataSource, NSTableViewDelegate {
        let model: Model
        weak var table: NSTableView?
        var firstRow = 1
        var updating = false
        init(_ model: Model) { self.model = model }
        func numberOfRows(in tableView: NSTableView) -> Int { 50 }
        func tableView(_ tableView: NSTableView, viewFor column: NSTableColumn?, row: Int) -> NSView? {
            NSTextField(labelWithString: "item \(row + 1)")
        }
        func tableViewSelectionDidChange(_ notification: Notification) {
            guard !updating, let table else { return }
            model.act("items", "value", table.selectedRow < 0 ? "" : "item \(table.selectedRow + 1)")
        }
        @objc func scrolled(_ notification: Notification) {
            guard let table else { return }
            let row = table.rows(in: table.visibleRect).location + 1
            if row != firstRow {
                firstRow = row
                model.act("items", "scroll", row)
            }
        }
    }
    func makeCoordinator() -> Coordinator { Coordinator(model) }
    func makeNSView(context: Context) -> NSScrollView {
        let table = NSTableView()
        table.addTableColumn(NSTableColumn(identifier: .init("item")))
        table.headerView = nil
        table.rowHeight = 22
        table.dataSource = context.coordinator
        table.delegate = context.coordinator
        table.setAccessibilityLabel("items")
        context.coordinator.table = table
        let scroll = NSScrollView()
        scroll.documentView = table
        scroll.hasVerticalScroller = true
        scroll.contentView.postsBoundsChangedNotifications = true
        NotificationCenter.default.addObserver(
            context.coordinator, selector: #selector(Coordinator.scrolled(_:)),
            name: NSView.boundsDidChangeNotification, object: scroll.contentView)
        return scroll
    }
    func updateNSView(_ scroll: NSScrollView, context: Context) {
        guard let table = context.coordinator.table else { return }
        let name = model.values["items"] as! String
        let row = Int(name.dropFirst("item ".count)).map { $0 - 1 } ?? -1
        guard row != table.selectedRow else { return }
        context.coordinator.updating = true
        table.selectRowIndexes((0..<50).contains(row) ? [row] : [], byExtendingSelection: false)
        context.coordinator.updating = false
    }
}

/// A row of buttons in an AppKit scroll view, which tells the first cell that shows at least its half.
private struct WideArea: NSViewRepresentable {
    let model: Model
    final class Coordinator: NSObject {
        let model: Model
        var firstCell = 1
        init(_ model: Model) { self.model = model }
        @objc func scrolled(_ notification: Notification) {
            guard let clip = notification.object as? NSClipView else { return }
            let cell = max(0, Int((clip.bounds.minX / 52).rounded())) + 1
            if cell != firstCell {
                firstCell = cell
                model.act("wide", "scroll", cell)
            }
        }
    }
    func makeCoordinator() -> Coordinator { Coordinator(model) }
    func makeNSView(context: Context) -> NSScrollView {
        let row = NSView(frame: NSRect(x: 0, y: 0, width: 30 * 52, height: 28))
        for index in 0..<30 {
            let cell = NSButton(title: "cell \(index + 1)", target: nil, action: nil)
            cell.frame = NSRect(x: index * 52, y: 0, width: 52, height: 28)
            cell.font = .systemFont(ofSize: 10)
            row.addSubview(cell)
        }
        let scroll = NSScrollView()
        scroll.documentView = row
        scroll.hasHorizontalScroller = true
        scroll.contentView.postsBoundsChangedNotifications = true
        NotificationCenter.default.addObserver(
            context.coordinator, selector: #selector(Coordinator.scrolled(_:)),
            name: NSView.boundsDidChangeNotification, object: scroll.contentView)
        return scroll
    }
    func updateNSView(_ scroll: NSScrollView, context: Context) {}
}
