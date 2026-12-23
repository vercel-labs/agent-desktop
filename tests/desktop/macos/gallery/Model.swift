import SwiftUI

/// The values of the controls, and what the app received. Only the UI thread uses it.
final class Model: ObservableObject {
    static let start: [String: Any] = [
        "check": false, "radio": "one", "tabs": "tab one", "stepper": 0, "slider": 0, "choice": "Alpha",
        "field": "", "secret": "", "notes": "", "branch": false, "items": "", "fold": false,
    ]
    @Published var values = Model.start
    @Published var lateShown = false
    @Published var lateEnabled = true
    @Published var focus = ""  // the control that gets the keyboard focus
    var effects: [[String: Any]] = []

    /// The views call this for each change from outside.
    func act(_ control: String, _ event: String, _ value: Any? = nil) {
        if event == "value" {
            values[control] = value
        }
        let last = effects.last
        let same = last?["control"] as? String == control && last?["event"] as? String == event
        if same, ["scroll", "hover"].contains(event) {
            effects.removeLast()
        }
        effects.append(["control": control, "event": event, "value": value ?? NSNull()])
    }

    /// SwiftUI calls the setter only for a change from outside.
    func binding<T>(_ control: String) -> Binding<T> {
        Binding(get: { self.values[control] as! T }, set: { self.act(control, "value", $0) })
    }
}
