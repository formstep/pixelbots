import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// One work page rather than another conversation. Its text retains its
/// author and outside-content warnings; only Chat has a prompt.
struct PhoneWork: View {
    let session: Session
    let store: FactoryStore
    let number: Int
    let tab: Tabs

    @Environment(Whereabouts.self) private var whereabouts

    private var detail: CardDetail? { store[card: number].value }
    private var gone: Bool {
        detail == nil && store[card: number].problem != nil
            && store.boards.value.map { !$0.contains { $0.numbers.contains(number) } } == true
    }

    private var result: ResultInfo? {
        guard detail?.card.isDone == true else { return nil }
        return store.shelf.result(ofCard: number)
    }

    var body: some View {
        let chat = store.chat(.card(number))
        Page(
            session, store, tab, needs: [.bots, .projects, .boards, .runs, .asks, .results, .card(number), .history(.card(number))],
            problems: gone ? [] : [store[card: number].problem, chat.problem, store.runs.problem, store.shelf.results.problem],
            isRead: gone || detail != nil, hasPrompt: false
        ) { seen in
            if let detail {
                PhoneWorkHead(detail: detail, seen: seen, result: result)
            }
        } content: { seen in
            if gone {
                EmptyLine("This work isn't here any more.")
            } else if let detail {
                // Measure the bounded request and Now together. Estimating
                // them as separate lazy rows can leave an empty tail after
                // a long request arrives over the initial skeleton.
                VStack(alignment: .leading, spacing: 0) {
                    if let result { PhoneFinishedWork(store: store, result: result) }
                    if let words = detail.card.isDone ? detail.finishedRequest : detail.asksFor {
                        if result != nil { PhoneSection(name: "What was asked") }
                        PhoneWorkText(detail: detail, words: words, store: store, seen: seen)
                    }
                    if result == nil { PhoneWorkNow(store: store, card: detail.card, seen: seen) }
                }
            }
        }
        .environment(\.pageInset, Phone.pageInset)
        .environment(\.phoneTalk, detail == nil || gone ? nil : .card(number))
        .onChange(of: detail != nil && !gone && whereabouts.writesOn == .card(number), initial: true) { _, writes in
            // The old ask page's unsigned Not yet action asks to write on
            // this card. Until #328/#329 replace that route, take it to the
            // one prompt without changing eligibility or sending anything.
            if writes { whereabouts.talk(about: .card(number), in: store) }
        }
    }
}
