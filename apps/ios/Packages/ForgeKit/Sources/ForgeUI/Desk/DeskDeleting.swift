#if os(macOS)
import AppKit
import ForgeStore
import ForgeText
import SwiftUI

/// The system's dialog before a project is deleted, and ⌘⌫ for the open one.
/// Return and esc both keep it: only a click on "Delete" deletes.
struct DeskDeleting: ViewModifier {
    let deleting: Deleting
    let store: FactoryStore?
    /// The project on screen, with nothing opened over it.
    let open: String?
    let device: Device

    func body(content: Content) -> some View {
        content
            .background { KeyListener(takes: takes) }
            .confirmationDialog(
                Text(verbatim: deleting.asked?.title ?? ""),
                isPresented: Binding(get: { deleting.asked != nil }, set: { if !$0 { deleting.asked = nil } }),
                titleVisibility: .visible, presenting: deleting.asked
            ) { asked in
                switch asked {
                case .goes(let what):
                    Button("Delete", role: .destructive) { Task { await deleting.delete(what) } }
                    Button("Cancel", role: .cancel) {}.keyboardShortcut(.defaultAction)
                case .refused, .failed, .unknown:
                    Button("Close", role: .cancel) {}.keyboardShortcut(.defaultAction)
                }
            } message: { asked in
                Text(verbatim: device.said(failure: asked.words))
            }
    }

    private static let backspace: UInt16 = 51
    private static let escape: UInt16 = 53

    /// Esc in the dialog: the system gives its default button no other key
    /// than Return. And ⌘⌫, but where you're writing: there it deletes what
    /// you wrote.
    private func takes(_ event: NSEvent, in window: NSWindow) -> Bool {
        if window.isSheet {
            guard event.keyCode == Self.escape, deleting.asked != nil else { return false }
            deleting.asked = nil
            return true
        }
        let held = event.modifierFlags.intersection([.command, .shift, .option, .control])
        guard event.keyCode == Self.backspace, held == .command, let open, let store, store.isHere else { return false }
        if let text = window.firstResponder as? NSTextView, text.isEditable, !text.string.isEmpty { return false }
        if !event.isARepeat { Task { await deleting.ask(open, in: store) } }
        return true
    }
}

extension Whereabouts {
    /// The project you're at. A card or a run opened over it, or a card
    /// beside its board, is what you're at then.
    func project(at chosen: DeskPlace?) -> String? {
        open[tab, default: []].isEmpty && beside == nil ? chosen?.project : nil
    }
}
#endif
