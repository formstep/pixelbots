#if os(macOS)
import AppKit

/// AppKit reports controlTextDidBeginEditing only after the first edit,
/// whereas the dock follows focus as soon as somebody enters the field.
final class MacDraftField: NSTextField {
    var didFocus: ((MacDraftField) -> Void)?

    override func becomeFirstResponder() -> Bool {
        let became = super.becomeFirstResponder()
        if became { didFocus?(self) }
        return became
    }
}
#endif
