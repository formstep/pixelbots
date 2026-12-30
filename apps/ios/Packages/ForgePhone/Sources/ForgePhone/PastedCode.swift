/// What a pasted text is (docs/spec-ios.md §5.1).
public enum PastedCode: Hashable, Sendable {
    case code(PairingCode)
    /// A code of another version than this app knows.
    case newer
    case none

    /// White space isn't the code's, which has none: some terminals copy a
    /// long line with breaks in it.
    public init(_ text: String) {
        let text = text.filter { !$0.isWhitespace }
        if let code = try? parsePairingCode(text: text) {
            self = .code(code)
        } else if let version = text.prefixMatch(of: /FORGE([0-9]+):/), version.1 != "1" {
            self = .newer
        } else {
            self = .none
        }
    }
}
