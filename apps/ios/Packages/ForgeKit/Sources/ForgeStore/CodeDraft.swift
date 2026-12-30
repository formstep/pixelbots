import ForgeLink

/// The text in the field for the pairing code, and when it's said what's
/// wrong with it (docs/spec-ios.md §5.1).
public struct CodeDraft: Hashable, Sendable {
    public private(set) var text = ""
    /// Whether nobody is at it any more.
    private var isDone = false

    public init() {}

    /// Takes the place of all that was there.
    public mutating func paste(_ pasted: String) { (text, isDone) = (pasted, true) }

    /// What the field holds as you write. Gives whether you pressed Return,
    /// which adds nothing, as a code has one line.
    public mutating func write(_ written: String) -> Bool {
        let isReturn = written == text + "\n"
        if !isReturn, written != text { (text, isDone) = (written, false) }
        return isReturn
    }

    /// The keyboard went.
    public mutating func putAway() { isDone = true }

    /// What's wrong with it, once you're done.
    public func problem(_ reading: CodeReading) -> String? {
        guard isDone, !text.isEmpty else { return nil }
        return switch reading {
        case .code: nil
        case .newer: "This code is from a newer Forge. Update the app."
        case .none: "That isn't a Forge pairing code."
        }
    }
}
