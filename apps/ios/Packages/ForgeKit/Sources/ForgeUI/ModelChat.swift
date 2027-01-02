import ForgeStore
import ForgeWire
import Foundation

/// Only complete sentences using the models in Settings are shortcuts. The
/// Mac still validates the command, stores the choice and decides what runs.
struct ModelRequest {
    let setting: ModelSetting
    let bot: String?

    var command: String {
        guard let bot else { return setting.command }
        return ":model @\(bot)" + setting.command.dropFirst(":model".count)
    }

    var words: String {
        if let bot {
            let name = setting.model.map(Self.name) ?? "the factory default"
            return "Use \(name) for @\(bot)."
        }
        guard let model = setting.model else { return "Restore the factory’s original model settings." }
        return "Use \(Self.name(model)) as the factory default."
    }

    static func name(_ model: String) -> String {
        switch model {
        case "gpt-6.1-sol": "GPT-6.1 Sol"
        case "gpt-6.1-terra": "GPT-6.1 Terra"
        case "gpt-6.3-astra": "GPT-6.3 Astra"
        case "sonnet", "haiku", "opus": model.capitalized
        case "Claude default": "the default Claude model"
        default: model
        }
    }

    static func read(_ text: String, bots: [BotInfo]) -> Self? {
        guard text.utf8.count < 256 else { return nil }
        let sentence = text.hasSuffix(".") ? text : text + "."
        let normalized = sentence.lowercased()
        guard normalized.hasPrefix("use ") || normalized.hasPrefix("restore ") else { return nil }
        let bot: String?
        if let at = sentence.lastIndex(of: "@") {
            let id = sentence[sentence.index(after: at)...].dropLast()
            guard valid(String(id)), bots.contains(where: { $0.id == id }) else { return nil }
            bot = String(id)
        } else {
            bot = nil
        }
        let defaults = Self(setting: .defaults, bot: bot)
        if normalized == defaults.words.lowercased() { return defaults }
        for provider in ModelSetting.Provider.allCases {
            for model in provider.models {
                let request = Self(setting: .selected(provider, model), bot: bot)
                let words = request.words
                if normalized == words.lowercased()
                    || normalized == words.replacingOccurrences(of: name(model), with: model).lowercased() {
                    return request
                }
            }
        }
        return nil
    }

    /// Keep queued messages readable without suggesting they succeeded.
    static func pending(_ command: String) -> Self? {
        guard command.hasPrefix(":model ") else { return nil }
        let parts = command.split(separator: " ", maxSplits: 2, omittingEmptySubsequences: false)
        if parts.count == 3, parts[1].hasPrefix("@") {
            let bot = String(parts[1].dropFirst())
            guard valid(bot), let setting = ModelSetting(note: ":model " + parts[2]) else { return nil }
            return Self(setting: setting, bot: bot)
        }
        return ModelSetting(note: command).map { Self(setting: $0, bot: nil) }
    }

    static func valid(_ id: String) -> Bool {
        guard let first = id.utf8.first, (97...122).contains(first), id.utf8.count <= 63, !id.hasSuffix("-")
        else { return false }
        return id.utf8.allSatisfy { (97...122).contains($0) || (48...57).contains($0) || $0 == 45 }
    }
}

/// Older history records the same status on a read and a write. Only
/// a receipt explicitly marked as saved can stand for a change.
struct ModelReceipt {
    let request: String
    let answer: String

    init?(_ message: MessageInfo) {
        guard message.authorKind == .known(.you), message.runId == nil, message.reply == nil,
              message.approval == nil, message.ended == nil,
              message.text.hasPrefix(":model "), message.text.utf8.count < 512 else { return nil }
        var fields = message.text.components(separatedBy: " · ")
        let saved = fields.last == "saved"
        if saved { fields.removeLast() }
        let setting: ModelSetting
        if fields.first == ":model" {
            let legacy = !saved && fields.dropFirst(2).elementsEqual([
                ":model codex gpt-6.1-sol", ":model claude sonnet", ":model default", ":model @bot",
            ])
            guard fields.count == 2 || legacy else { return nil }
            let label = fields[1]
            let prefix = "factory defaults ("
            if label.hasPrefix(prefix), label.last == ")" {
                let model = String(label.dropFirst(prefix.count).dropLast())
                guard let name = Self.name(model) else { return nil }
                setting = .defaults
                answer = "The factory uses its original settings. The default is \(name)."
            } else {
                guard let selection = Self.selection(label) else { return nil }
                setting = selection
                answer = "The factory default is \(ModelRequest.name(label)). It applies when work starts or resumes."
            }
            request = saved ? ModelRequest(setting: setting, bot: nil).words : "What’s the factory’s default model?"
            return
        }
        guard fields.count == 3, fields[0].hasPrefix(":model @"), let effective = Self.name(fields[1]) else { return nil }
        let bot = String(fields[0].dropFirst(":model @".count))
        guard ModelRequest.valid(bot) else { return nil }
        let suffix = " inactive with this factory setting"
        switch fields[2] {
        case "inherits factory":
            setting = .defaults
            answer = "@\(bot) follows the factory settings and will use \(effective)."
        case "individual model":
            guard let selection = Self.selection(fields[1]) else { return nil }
            setting = selection
            answer = "@\(bot) will use \(effective) when work starts or resumes."
        case let detail where detail.hasSuffix(suffix):
            let model = String(detail.dropLast(suffix.count))
            guard let selection = Self.selection(model) else { return nil }
            setting = selection
            answer = "The factory settings keep \(ModelRequest.name(model)) inactive. @\(bot) will use \(effective) for now."
        default: return nil
        }
        request = saved ? ModelRequest(setting: setting, bot: bot).words : "Which model does @\(bot) use?"
    }

    private static func selection(_ model: String) -> ModelSetting? {
        let provider = model.hasPrefix("gpt-") ? "codex" : "claude"
        return ModelSetting(note: ":model \(provider) \(model)")
    }

    private static func name(_ model: String) -> String? {
        guard model == "Claude default" || selection(model) != nil else { return nil }
        return ModelRequest.name(model)
    }
}
