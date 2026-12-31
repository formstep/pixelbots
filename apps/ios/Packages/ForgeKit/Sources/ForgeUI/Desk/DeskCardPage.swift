#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// One piece of work, from Projects, a timeline, Results or a numbered link.
/// The underlying card and conversation stay intact; only Chat has a prompt.
struct DeskCardPage: View {
    let session: Session
    let store: FactoryStore
    let number: Int

    var body: some View {
        let read = store[card: number]
        Page(
            session, store, .chats,
            needs: store.isHere
                ? [.card(number), .chat(.card(number)), .bots, .projects, .runs, .results]
                : [.card(number), .chat(.card(number)), .bots, .projects, .runs],
            problems: [read.problem], isRead: read.value != nil, hasPrompt: false
        ) { _ in
        } content: { _ in
            if let detail = read.value {
                DeskWorkPage(session: session, store: store, detail: detail)
            }
        }
        .onDesk("", wide: Desk.workPage, saysName: false) {
            DeskTalk(label: "Talk about this", words: "#\(number) ")
        }
    }
}
#endif
