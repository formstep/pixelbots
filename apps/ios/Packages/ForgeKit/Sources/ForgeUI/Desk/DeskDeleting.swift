#if os(macOS)
import AppKit
import ForgeStore
import ForgeText
import SwiftUI

/// The system's dialog before a project or a bot is deleted, and ⌘⌫ for the
/// open one. Return and esc both keep it: only a click on "Delete" deletes.
struct DeskDeleting: ViewModifier {
    let deleting: Deleting
    let store: FactoryStore?
    /// What's on screen, with nothing opened over it.
    let open: Deletable?
    let device: Device

    func body(content: Content) -> some View {
        content
            .background { KeyListener(takes: takes) }
            .confirmationDialog(
                Text(verbatim: deleting.asked?.title ?? ""),
                isPresented: Binding(get: { deleting.asked != nil }, set: { if !$0 { deleting.asked = nil } }),
                titleVisibility: .visible, presenting: deleting.asked
            ) { asked in
                if let it = asked.goes {
                    Button("Delete", role: .destructive) { Task { await deleting.delete(it) } }
                    Button("Cancel", role: .cancel) {}.keyboardShortcut(.defaultAction)
                } else {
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

extension View {
    /// "Delete…" in its menu, on the Mac that has the factory.
    func deletes(_ it: Deletable, by deleting: Deleting, in store: FactoryStore) -> some View {
        contextMenu {
            if store.isHere {
                Button("Delete…", role: .destructive) { Task { await deleting.ask(it, in: store) } }
            }
        }
    }
}

extension Whereabouts {
    /// The project or the bot you're at. A card or a run opened over it, or a
    /// card beside its board, is what you're at then.
    func deletable(at chosen: DeskPlace?) -> Deletable? {
        open[tab, default: []].isEmpty && beside == nil ? chosen?.deletable : nil
    }
}

extension DeskPlace {
    /// Whose page it is.
    var deletable: Deletable? { project.map(Deletable.project) ?? bot.map(Deletable.bot) }
}
#endif
