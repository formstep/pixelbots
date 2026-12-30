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
            !parts[2].isEmpty, parts[2].utf8.count <= 80,
            parts[2].utf8.allSatisfy({ byte in
                (65...90).contains(byte) || (97...122).contains(byte)
                    || (48...57).contains(byte) || [45, 46, 95].contains(byte)
            })
        else { return nil }
        let model = String(parts[2])
        // Match the Mac's models::parse contract, including custom names.
        switch provider {
        case .codex:
            guard model.hasPrefix("gpt-"), model.utf8.count > 4 else { return nil }
        case .claude:
            guard provider.models.contains(model) || model.hasPrefix("claude-") else { return nil }
        }
        self = .selected(provider, model)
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
