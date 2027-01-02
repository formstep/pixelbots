#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// One piece of work, from Projects, a timeline, Results or a numbered link.
/// The underlying card and conversation stay intact. Its prompt writes to the
/// lead about the card.
struct DeskCardPage: View {
    let session: Session
    let store: FactoryStore
    let number: Int

    private var needs: Set<Need> {
        var needs: Set<Need> = [.card(number), .chat(.card(number)), .bots, .boards, .projects, .runs]
        if store.isHere { needs.insert(.results) }
        return needs
    }

    var body: some View {
        let read = store[card: number]
        Page(
            session, store, .chats,
            needs: needs,
            writer: Writer(store, .about(.card(number))),
            problems: [read.problem], isRead: read.value != nil, hasPrompt: read.value != nil
        ) { _ in
        } content: { seen in
            if let detail = read.value {
                DeskWorkPage(seen: seen, store: store, detail: detail)
            }
        }
        .onDesk(read.value?.card.isDone == true && store.shelf.result(ofCard: number) != nil
                ? "Result" : "Card", wide: Desk.workPage)
    }
}
#endif
