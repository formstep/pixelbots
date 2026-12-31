#if os(macOS)
import AppKit
import SwiftUI

/// What fills the window: one picture, and the one it's compared with.
struct Enlarged: Equatable {
    let before: NSImage?
    let after: NSImage
    var isBefore: Bool
}

extension EnvironmentValues {
    @Entry var enlarge = Handed<(Enlarged) -> Void> { _ in }
}

/// Shared by a work page, all results of a project, and the Done question.
/// The page stays behind it. Only Escape or a click beside the image closes it.
struct EnlargedView: View {
    @Binding var shown: Enlarged?
    @FocusState private var hasKeys: Bool
    @State private var beforeFrame = CGRect.zero
    @State private var afterFrame = CGRect.zero

    var body: some View {
        if let pictures = shown {
            VStack(spacing: Space.l) {
                Text(pictures.isBefore && pictures.before != nil ? "Before" : "After")
                    .type(.footnote).foregroundStyle(Paint.onStage)
                    .accessibilityAddTraits(.isHeader)
                ZStack {
                    picture(pictures.after, isBefore: false)
                    if let before = pictures.before {
                        picture(before, isBefore: true).opacity(pictures.isBefore ? 1 : 0)
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
            .padding(Space.xxl)
            .background(Paint.stage)
            .coordinateSpace(.named("enlarged-picture"))
            .contentShape(.rect)
            .onTapGesture { point in
                let image = pictures.isBefore && pictures.before != nil ? beforeFrame : afterFrame
                if Self.isOutside(point, image: image) { shown = nil }
            }
            .focusable()
            .focusEffectDisabled()
            .focused($hasKeys)
            .background { KeyListener(takes: keys) }
            .onExitCommand { shown = nil }
            .onAppear { hasKeys = true }
            .transition(.opacity)
            .accessibilityAddTraits(.isModal)
            .accessibilityAction(.escape) { shown = nil }
            .accessibilityAction(named: "Close picture") { shown = nil }
        }
    }

    static func isOutside(_ point: CGPoint, image: CGRect) -> Bool { !image.contains(point) }

    private func keys(_ event: NSEvent, in window: NSWindow) -> Bool {
        guard shown != nil, event.modifierFlags.intersection([.command, .option, .control]).isEmpty else { return false }
        switch event.keyCode {
        case 53: shown = nil
        case 123, 124:
            if shown?.before != nil { shown?.isBefore = event.keyCode == 123 }
        default: return false
        }
        return true
    }

    private func picture(_ picture: NSImage, isBefore: Bool) -> some View {
        Image(nsImage: picture).resizable().scaledToFit()
            .clipShape(.rect(cornerRadius: Corner.box))
            .onGeometryChange(for: CGRect.self) { $0.frame(in: .named("enlarged-picture")) } action: { frame in
                if isBefore { beforeFrame = frame } else { afterFrame = frame }
            }
    }
}
#endif
