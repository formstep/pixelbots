import ForgeStore
import ForgeText
import SwiftUI

/// Non-decision metadata follows the answers in either app. Nothing
/// needed for approval belongs here.
struct AskDetails: View {
    let page: AskPage
    var talk: Talk?
    var compact = false

    var body: some View {
        let facts = page.facts.filter { $0.name == "asked" }
        if compact, facts.count == 1, let asked = facts.first {
            Text(verbatim: "Asked \(asked.value)").type(.footnote).foregroundStyle(Paint.muted)
        } else if !facts.isEmpty {
            Facts(facts: facts)
        }
        if case .mention(let chat) = page.answers, let talk {
            OpensChat(name: chat, talk: talk)
        }
    }
}
