import ForgeStore
import ForgeText
import SwiftUI

/// Non-decision metadata follows the answers in either app. Nothing
/// needed for approval belongs here.
struct AskDetails: View {
    let page: AskPage
    var talk: Talk?

    var body: some View {
        let facts = page.facts.filter { $0.name == "asked" }
        if !facts.isEmpty { Facts(facts: facts) }
        if case .mention(let chat) = page.answers, let talk {
            OpensChat(name: chat, talk: talk)
        }
    }
}
