import SwiftUI

/// What stands over a chat's messages, and how they fade out under it. It
/// reads the fade itself, so that the messages aren't built anew with each
/// step of it.
struct ChatTopEdge<Content: View>: View {
    let scroll: ChatScroll
    let previous: PreviousMessage
    @ViewBuilder let content: Content

    @Environment(\.isDesk) private var isDesk

    var body: some View {
        TopEdge(
            faded: previous.hasLane ? scroll.fadedUnderLane : scroll.faded,
            reach: isDesk ? Space.l : Space.xxxl
        ) { content }
    }
}
