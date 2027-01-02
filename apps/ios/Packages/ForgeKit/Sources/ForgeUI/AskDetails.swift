import ForgeStore
import ForgeText
import SwiftUI

/// The phone keeps the request time. Both apps keep the link back to chat.
struct AskDetails: View {
    let page: AskPage
    var talk: Talk?
    var compact = false
    @Environment(\.isDesk) private var isDesk

    var body: some View {
        if !isDesk, let asked = page.facts.first(where: { $0.name == "asked" }) {
            if compact {
                Text(verbatim: "Asked \(asked.value)").type(.footnote).foregroundStyle(Paint.muted)
            } else {
                Facts(facts: [asked])
            }
        }
        if case .mention(let chat) = page.answers, let talk {
            OpensChat(name: chat, talk: talk)
        }
    }
}
