import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

extension FactoryStore {
    /// The navigation title and the body change together as results arrive.
    func phoneResult(for number: Int) -> ResultInfo? {
        guard self[card: number].value?.card.isDone == true else { return nil }
        return shelf.result(ofCard: number)
    }
}

/// One work page rather than another conversation. Its text retains its
/// author. What you write on it goes to Chat.
struct PhoneWork: View {
    let session: Session
    let store: FactoryStore
    let number: Int
    let tab: Tabs

    @Environment(Whereabouts.self) private var whereabouts

    private var detail: CardDetail? { store[card: number].value }
    private var gone: Bool { store.isGone(.card(number)) }

    var body: some View {
        let result = store.phoneResult(for: number)
        let chat = store.chat(.card(number))
        Page(
            session, store, tab, needs: [.bots, .projects, .boards, .runs, .asks, .results, .card(number), .history(.card(number))],
            writer: gone ? nil : Writer(store, .about(.card(number))),
            problems: gone ? [] : [store[card: number].problem, chat.problem, store.runs.problem, store.shelf.results.problem],
            isRead: gone || detail != nil, hasPrompt: !gone
        ) { seen in
            if let detail {
                PhoneWorkHead(detail: detail, seen: seen, result: result)
            }
        } content: { seen in
            if gone {
                EmptyLine("This work isn't here any more.")
            } else if let detail {
                // Keep the update and bounded request together. Separate lazy
                // estimates can leave an empty tail when long text arrives.
                VStack(alignment: .leading, spacing: 0) {
                    if let result {
                        PhoneFinishedWork(store: store, result: result)
                    } else {
                        PhoneWorkNow(store: store, card: detail.card, seen: seen)
                    }
                    if let words = detail.request(showingResult: result != nil) {
                        PhoneSection(name: "What was asked")
                        PhoneWorkText(detail: detail, words: words, store: store, seen: seen)
                    }
                }
            }
        }
        .environment(\.pageInset, Phone.pageInset)
        .onChange(of: detail != nil && !gone && whereabouts.writesOn == .card(number), initial: true) { _, writes in
            // The old ask page's unsigned Not yet action asks to write on
            // this card. Until #328/#329 replace that route, take it to the
            // one prompt without changing eligibility or sending anything.
            if writes { whereabouts.write(about: number, in: store) }
        }
    }
}
