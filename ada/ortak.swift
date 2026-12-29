import ActivityKit
import AppIntents

/// What Masa shows in the menu bar. Every word comes from Masa (`src/island.rs`).
struct MasaAttributes: ActivityAttributes {
    struct ContentState: Codable, Hashable {
        struct Row: Codable, Hashable {
            var job, title, line, color: String
        }
        struct Question: Codable, Hashable {
            var job, title, text, action, kind, token: String
            var choices: [String]
        }
        var working, waiting: Int
        var summary: String
        var rows: [Row]
        var question: Question?
    }
}

/// A press in the menu bar. It runs inside Masa, not in the extension that draws it.
struct Press: LiveActivityIntent {
    static let title: LocalizedStringResource = "Kapsül düğmesi"
    static let isDiscoverable = false

    @Parameter(title: "kind") var kind: String
    @Parameter(title: "job") var job: String
    @Parameter(title: "value") var value: String
    @Parameter(title: "token") var token: String

    init() {}

    init(_ kind: String, job: String, value: String = "", token: String = "") {
        self.kind = kind
        self.job = job
        self.value = value
        self.token = token
    }

    func perform() async throws -> some IntentResult {
        Host.pressed?([kind, job, value, token])
        return .result()
    }
}

enum Host {
    nonisolated(unsafe) static var pressed: (([String]) -> Void)?
}
