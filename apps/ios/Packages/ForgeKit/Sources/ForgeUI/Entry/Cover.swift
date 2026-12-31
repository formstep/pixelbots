import ForgeStore
import SwiftUI

/// What stands in place of every screen while the app is locked or you
/// aren't in it (docs/spec-ios.md §5.15, §9.3): the app's mark, and the way
/// in where one is needed. Nothing of the factory is on it.
struct Cover: View {
    let entry: Entry

    var body: some View {
        ZStack {
            Rectangle().fill(Paint.canvas).ignoresSafeArea()
            AppMark()
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .ignoresSafeArea()
        }
        .overlay(alignment: .bottom) {
            if entry.isLocked {
                WideButton("Unlock", system: .faceId, act: entry.unlock)
                    .padding(.horizontal, Space.xxxl)
                    .padding(.bottom, Space.xxl)
            }
        }
    }
}

/// Puts the cover over a screen at once, and takes it away with a fade.
struct Covered: ViewModifier {
    let entry: Entry

    func body(content: Content) -> some View {
        content
            .accessibilityHidden(entry.isCovered)
            .overlay {
                ZStack {
                    if entry.isCovered {
                        Cover(entry: entry)
                            .transition(.asymmetric(insertion: .identity, removal: .opacity))
                    }
                }
                .animation(Motion.fade, value: entry.isCovered)
            }
            .coversSheets(entry)
    }
}
