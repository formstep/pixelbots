/// A factory-wide setting read only from a supported `:model` preview.
public enum ModelSetting: Hashable, Sendable {
    case defaults
    case selected(Provider, String)

    public enum Provider: String, CaseIterable, Sendable {
        case codex, claude

        public var name: String { self == .codex ? "Codex" : "Claude Code" }
        public var models: [String] {
            switch self {
            case .codex: ["gpt-6.1-sol", "gpt-6.1-terra", "gpt-6.3-astra"]
            case .claude: ["opus", "sonnet", "haiku"]
            }
        }
    }

    public init?(note: String?) {
        guard let note else { return nil }
        if note == ":model default" { self = .defaults; return }
        let parts = note.split(separator: " ", omittingEmptySubsequences: false)
        guard parts.count == 3, parts[0] == ":model",
            let provider = Provider(rawValue: String(parts[1])),
            !parts[2].isEmpty,
            !parts[2].contains(where: \.isWhitespace),
            !parts[2].unicodeScalars.contains(where: { $0.properties.generalCategory == .control })
        else { return nil }
        self = .selected(provider, String(parts[2]))
    }

    public var provider: Provider? {
        if case .selected(let provider, _) = self { provider } else { nil }
    }

    public var model: String? {
        if case .selected(_, let model) = self { model } else { nil }
    }

    public var command: String {
        switch self {
        case .defaults: ":model default"
        case .selected(let provider, let model): ":model \(provider.rawValue) \(model)"
        }
    }
}
