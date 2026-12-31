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
    /// Fills the window with a picture.
    @Entry var enlarge = Handed<(Enlarged) -> Void> { _ in }
}

/// Over the whole window until you click or press Escape. Before and after
/// turn into each other in one place, so what changed jumps out.
struct EnlargedView: View {
    @Binding var shown: Enlarged?

    @FocusState private var hasKeys: Bool

    var body: some View {
        if let pictures = shown {
            VStack(spacing: Space.l) {
                ZStack {
                    picture(pictures.after)
                    if let before = pictures.before {
                        picture(before).opacity(pictures.isBefore ? 1 : 0)
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                if pictures.before != nil {
                    Picker("Show", selection: isBefore) {
                        Text("Before").tag(true)
                        Text("After").tag(false)
                    }
                    .pickerStyle(.segmented)
                    .labelsHidden()
                    .fixedSize()
                }
            }
            .padding(Space.xxl)
            .background(Paint.stage)
            .contentShape(.rect)
            .onTapGesture { shown = nil }
            .focusable()
            .focusEffectDisabled()
            .focused($hasKeys)
            .onKeyPress(.leftArrow) { turn(toBefore: true) }
            .onKeyPress(.rightArrow) { turn(toBefore: false) }
            .onExitCommand { shown = nil }
            .onAppear { hasKeys = true }
            .transition(.opacity)
            .accessibilityAddTraits(.isModal)
            .accessibilityAction(.escape) { shown = nil }
        }
    }

    private var isBefore: Binding<Bool> {
        Binding(get: { shown?.isBefore ?? false }, set: { shown?.isBefore = $0 })
    }

    private func turn(toBefore: Bool) -> KeyPress.Result {
        guard shown?.before != nil else { return .ignored }
        shown?.isBefore = toBefore
        return .handled
    }

    private func picture(_ picture: NSImage) -> some View {
        Image(nsImage: picture)
            .resizable()
            .scaledToFit()
            .clipShape(.rect(cornerRadius: Corner.box))
    }
}
#endif
