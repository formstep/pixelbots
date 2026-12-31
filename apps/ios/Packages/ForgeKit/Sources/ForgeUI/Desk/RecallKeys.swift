#if os(macOS)
import AppKit
import SwiftUI

/// Mounted only without a pop-up, whose arrows always come first.
struct RecallKeys: View {
    let move: (Bool) -> Bool

    var body: some View {
        KeyListener { event, window in
            guard !window.isSheet, event.keyCode == 126 || event.keyCode == 125,
                event.modifierFlags.isDisjoint(with: [.shift, .command, .option, .control]),
                let editor = window.firstResponder as? NSTextView, !editor.hasMarkedText()
            else { return false }
            guard move(event.keyCode == 126) else { return false }
            // The binding redraws the native editor on the next turn.
            Task { @MainActor [weak editor] in
                await Task.yield()
                guard let editor, editor.window?.firstResponder === editor else { return }
                editor.setSelectedRange(NSRange(location: editor.string.utf16.count, length: 0))
            }
            return true
        }
    }
}
#endif
