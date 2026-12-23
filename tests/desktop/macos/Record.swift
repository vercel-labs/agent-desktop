import Foundation

/// What the app received, and the lies it tells. A lock guards it: the app answers while its UI thread is blocked.
final class Record {
    static let controls = ["press", "field", "check", "slider", "choice", "fold"]
    private static let treeLies = ["absent", "partial", "bounds", "twin"]
    private static let repeatable = ["move", "resize", "scroll", "wheel", "hover", "click"]

    private let lock = NSRecursiveLock()  // recursive, because a locked block can ask `told`
    private var generation = 0  // delayed work of an earlier case must not change this one
    private var effects: [[String: Any]] = []
    private var stale: [String: Any] = [:]
    private var staleUntil: [String: Date] = [:]
    var step = "find"
    var focus = ""
    var pending = 0
    var scroll = 1
    var stubborn = false
    var thawed = false  // ends a `hang`; the runner asks for it when the command has ended
    var armed: [String: Set<String>] = [:]
    var values: [String: Any] = [:]
    var window: [String: Any] = [:]

    private let intrude: () -> Void

    init(intrude: @escaping () -> Void) {
        self.intrude = intrude
        clear()
    }

    func locked<T>(_ body: () -> T) -> T {
        lock.lock()
        defer { lock.unlock() }
        return body()
    }

    func clear() {
        let start: [(String, Any)] = [
            ("field", ""), ("check", false), ("slider", 0), ("choice", "Alpha"), ("fold", false),
        ]
        locked {
            generation += 1
            step = "find"
            focus = ""
            pending = 0
            scroll = 1
            stubborn = false
            armed = [:]
            effects = []
            stale = [:]
            staleUntil = [:]
            for (name, value) in start {
                values[name] = value
                values["twin " + name] = value
            }
        }
    }

    func arm(_ control: String, _ lies: Set<String>) {
        locked {
            armed[control] = lies
            step = "find"
            thawed = false
        }
    }

    func told(_ control: String, _ lie: String) -> Bool {
        locked {
            let lies = armed[control] ?? []
            guard Record.treeLies.contains(lie) else {
                return lies.contains(lie + "@" + step)
            }
            // A change of the tree that starts in `act` or `confirm` stays.
            let reached = step == "find" ? ["find"] : step == "act" ? ["act"] : ["act", "confirm"]
            return reached.contains { lies.contains(lie + "@" + $0) }
        }
    }

    func add(_ control: String, _ event: String, _ value: Any? = nil) {
        locked {
            // A repeated gesture replaces the last effect, so that the rule `once` can judge it.
            let repeated = Record.repeatable.contains(event)
                && effects.last?["control"] as? String == control
                && effects.last?["event"] as? String == event
            if repeated {
                effects.removeLast()
            }
            effects.append(["control": control, "event": event, "value": value ?? NSNull()])
        }
    }

    func forgetEffects() {
        locked { effects = [] }
    }

    /// The value that the tree shows, which a lie can hold back.
    func shown(_ key: String) -> Any {
        locked {
            let deaf = step == "confirm" && told(key, "deaf")
            let late = staleUntil[key].map { $0 > Date() } == true
            return (deaf || late ? stale[key] : nil) ?? values[key] ?? false
        }
    }

    /// Runs on the UI thread when an action reaches the app.
    func arrive(_ control: String, _ event: String, _ value: Any? = nil) {
        let twin = control.hasPrefix("twin ")
        let target = twin ? "" : control  // no lie aims at a twin
        locked { step = "act" }
        if told(target, "intrude") {
            intrude()
        }
        let deaf = told(target, "deaf")
        let late = told(target, "late")
        if deaf {
            locked { step = "confirm" }
            return
        }
        if told(target, "hang") {
            stall()
        }
        let born = locked { generation }
        let effect = { [self] in
            guard born == locked({ generation }) else {
                return
            }
            locked {
                stale[control] = values[control]
                step = "confirm"
                if event == "value" {
                    values[control] = value
                } else if event == "focus" {
                    focus = control
                }
                if told(target, "late") {
                    staleUntil[control] = Date() + 1.5
                }
            }
            add(twin ? "twin" : control, event, value)
            if told(target, "hang") {
                later(0) { self.stall() }
            }
            if told(target, "intrude") {
                later(0.3, intrude)
            }
        }
        if late {
            later(1.5, effect)
        } else {
            effect()
        }
    }

    /// Work on the UI thread that `pending` counts until it is done.
    private func later(_ seconds: Double, _ work: @escaping () -> Void) {
        let born: Int = locked {
            pending += 1
            return generation
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + seconds) { [self] in
            if born == locked({ generation }) {
                work()
                locked { pending -= 1 }
            }
        }
    }

    private func stall() {
        locked { pending += 1 }
        let end = Date() + 5
        while Date() < end, !locked({ thawed }) {
            Thread.sleep(forTimeInterval: 0.02)
        }
        locked { pending -= 1 }
    }

    /// Each read of a control passes here, for the lies of the step `find` that act on a read.
    func read(_ control: String) {
        guard locked({ step == "find" }) else {
            return
        }
        if told(control, "late") {
            Thread.sleep(forTimeInterval: 0.3)
        }
        if locked({ armed[control]?.remove("hang@find") != nil }) {
            stall()
        }
    }

    func state() -> [String: Any] {
        locked {
            var real = values.filter { !$0.key.hasPrefix("twin ") }
            real["scroll"] = scroll
            return ["step": step, "pending": pending, "effects": effects, "values": real, "window": window]
        }
    }
}
