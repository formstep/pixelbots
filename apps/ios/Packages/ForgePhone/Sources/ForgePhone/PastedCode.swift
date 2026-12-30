/// What a pasted text is (docs/spec-ios.md §5.1).
public enum PastedCode: Hashable, Sendable {
    case code(PairingCode)
    /// A code of another version than this app knows.
    case newer
    case none

    /// The space and the line's end around it, which come with a copy from a
    /// terminal, aren't the code's.
    public init(_ text: String) {
        let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if let code = try? parsePairingCode(text: text) {
            self = .code(code)
        } else if let version = text.prefixMatch(of: /FORGE([0-9]+):/), version.1 != "1" {
            self = .newer
        } else {
            self = .none
        }
    }
}
