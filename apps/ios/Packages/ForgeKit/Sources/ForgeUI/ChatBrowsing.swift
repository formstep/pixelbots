import ForgeStore
import SwiftUI

/// What scrolling back in a chat leads to: older pages, the lane of the
/// button to your previous message, and its jump. It reads where the chat
/// stands, so that the messages aren't built anew at each row that passes.
struct ChatBrowsing: ViewModifier {
    let store: FactoryStore
    let talk: Talk
    let scroll: ChatScroll
    let previous: PreviousMessage
    let isReadable: Bool
    let focus: AccessibilityFocusState<String?>.Binding

    private struct Top: Equatable {
        /// Whether what's before it is wanted.
        let isWanted: Bool
        let seq: Int?
    }

    private struct Lane: Equatable {
        let browses: Bool
        let hasOlder: Bool
        let hasCandidate: Bool
        let state: PreviousMessage.State
    }

    private var chat: ChatStore { store.chat(talk) }

    /// After a failure nothing is asked by itself. Once trying again took it
    /// away, or the Mac is reached again, what was wanted still is.
    private var top: Top {
        Top(
            isWanted: scroll.isNearTop && (scroll.browses || scroll.fits) && chat.hasOlder
                && !previous.ownsPaging && chat.problem == nil && store.isConnected,
            seq: chat.messages.first?.seq)
    }

    private var lane: Lane {
        Lane(
            browses: scroll.browses, hasOlder: chat.hasOlder,
            hasCandidate: previous.candidate != nil, state: previous.state)
    }

    func body(content: Content) -> some View {
        content
            // Whoever scrolls ends the search and the jump.
            .onAppear { scroll.onTakeover = { previous.cancel() } }
            .onChange(of: scroll.firstVisible, initial: true) { previous.sees($1) }
            .onChange(of: lane, initial: true) {
                previous.keepsLane(browses: $1.browses, hasOlder: $1.hasOlder)
            }
            // Coming near the top reads what's before it.
            .onChange(of: top, initial: true) {
                if $1.isWanted { Task { await store.readOlder(in: talk, once: scroll.awaitsOlder) } }
            }
            .onChange(of: previous.ready, initial: true) {
                if isReadable { previous.goes(in: scroll, isReadable: true) }
            }
            .onChange(of: isReadable) {
                if $1 { previous.goes(in: scroll, isReadable: true) }
            }
            // Once, so that nobody who reads on is pulled back.
            .onChange(of: previous.landed) { _, id in
                if let id, isReadable { focus.wrappedValue = id }
            }
            .onChange(of: previous.state) {
                if let words = $1.words { AccessibilityNotification.Announcement(words).post() }
            }
            .onDisappear {
                previous.cancel()
                scroll.motion.ends()
            }
    }
}
