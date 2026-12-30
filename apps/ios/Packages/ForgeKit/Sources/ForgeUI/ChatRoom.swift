import Observation
import SwiftUI

/// What room a chat's messages have between what stands over and under them.
@MainActor @Observable
final class ChatRoom {
    /// The height the messages scroll in.
    var viewport = CGFloat.infinity
    /// From the bar down to the dock.
    var screen = CGFloat.infinity
    /// What stands under the bar, and how much of it there is room for.
    var chrome: CGFloat = 0
    var head: CGFloat = 0

    /// Whether a whole line can be read. All of the chrome counts, also what
    /// has to scroll, so that hiding something can't change the answer.
    func isReadable(_ measures: Measures) -> Bool {
        viewport - max(0, chrome - head) >= measures.scale(.reading).line + Space.l + Space.xxl
    }
}

extension View {
    /// Keeps its place while it isn't shown, and can't be tapped or heard.
    func shown(_ isShown: Bool) -> some View {
        opacity(isShown ? 1 : 0)
            .allowsHitTesting(isShown)
            .accessibilityHidden(!isShown)
    }
}
