#if os(macOS)
import AppKit
import SwiftUI

/// An explicitly measured stand-in for Mac picture tests, never shipped on
/// iPhone. SwiftUI's AppKit field adapter can retain an earlier font's height
/// even with a correctly sized parent and a correct native sizeThatFits.
/// These tests check the surrounding layout; PixelbotsLayoutTests checks the
/// actual SwiftUI field on iOS, including its identity, focus and selection.
struct MacDraft: NSViewRepresentable {
    @Binding var text: String
    let hint: Hint
    let lines: Int
    var isWriting: FocusState<Bool>.Binding

    @Environment(\.measures) private var measures
    @Environment(\.colorScheme) private var scheme

    func makeNSView(context: Context) -> MacDraftField {
        let field = MacDraftField()
        field.didFocus = { [weak coordinator = context.coordinator] field in
            coordinator?.didFocus(field)
        }
        field.isEditable = true
        field.isSelectable = true
        field.isBezeled = false
        field.isBordered = false
        field.drawsBackground = false
        field.focusRingType = .none
        field.usesSingleLineMode = false
        field.cell?.wraps = true
        field.cell?.isScrollable = false
        field.lineBreakMode = .byWordWrapping
        field.delegate = context.coordinator
        updateNSView(field, context: context)
        return field
    }

    func updateNSView(_ field: MacDraftField, context: Context) {
        context.coordinator.parent = self
        Faces.register()
        field.font = NSFont(name: Faces.name(.regular, isBold: measures.isBold), size: measures.body.size)
        field.textColor = .init(Paint.text.color(scheme))
        field.maximumNumberOfLines = lines
        field.setAccessibilityLabel(hint.spoken)
        // A redraw or font change must not replace the editor's text or move
        // its cursor. Only a different draft (sending, for instance) does.
        if field.stringValue != text { field.stringValue = text }
        if let editor = field.currentEditor() {
            editor.font = field.font
            editor.textColor = field.textColor
        }
    }

    func sizeThatFits(_ proposal: ProposedViewSize, nsView: MacDraftField, context: Context) -> CGSize? {
        guard let width = proposal.width, width.isFinite else { return nil }
        // SwiftUI proposes an alignment rect. AppKit wraps at the full
        // field width, including the space outside that rect on both sides.
        let frame = nsView.frame(forAlignmentRect: CGRect(x: 0, y: 0, width: width, height: 0))
        let height = nsView.sizeThatFits(
            CGSize(width: frame.width, height: .greatestFiniteMagnitude)).height
        return CGSize(width: width, height: height)
    }

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    @MainActor
    final class Coordinator: NSObject, NSTextFieldDelegate {
        var parent: MacDraft
        private var reportingFocus: Task<Void, Never>?

        init(_ parent: MacDraft) { self.parent = parent }

        /// SwiftUI's .focused owns focus requests. Report a native entry
        /// only after AppKit has installed its editor, never from updateNSView.
        func didFocus(_ field: NSTextField) {
            guard reportingFocus == nil else { return }
            reportingFocus = Task { @MainActor [weak self, weak field] in
                guard let self else { return }
                defer { reportingFocus = nil }
                guard let field, let editor = field.currentEditor(),
                    field.window?.firstResponder === editor
                else { return }
                focus(true)
            }
        }

        func controlTextDidChange(_ notification: Notification) {
            guard let field = notification.object as? NSTextField else { return }
            parent.text = field.stringValue
        }

        func focus(_ isWriting: Bool) {
            if parent.isWriting.wrappedValue != isWriting { parent.isWriting.wrappedValue = isWriting }
        }

        func controlTextDidBeginEditing(_ notification: Notification) { focus(true) }

        func controlTextDidEndEditing(_ notification: Notification) { focus(false) }

        func control(
            _ control: NSControl, textView: NSTextView, doCommandBy commandSelector: Selector
        ) -> Bool {
            guard commandSelector == #selector(NSResponder.insertNewline(_:)) else { return false }
            textView.insertNewlineIgnoringFieldEditor(nil)
            return true
        }
    }
}
#endif
