import Testing

@testable import ForgeText

private let bots = ["lead", "developer", "designer", "qa"]
private let projects = ["shop", "mobile till"]

private func offers(_ text: String) -> [Offer] {
    Offers(for: text, bots: bots, projects: projects)?.items ?? []
}

private func taking(_ offer: Offer, _ text: String) -> String? {
    Offers(for: text, bots: bots, projects: projects)?.text(taking: offer)
}

@Test func aSlashListsWhatThereIs() {
    #expect(offers("/") == Command.allCases.map(Offer.command))
    #expect(offers("/new") == [.command(.newProject), .command(.newBot)])
    #expect(offers("/bot") == [.command(.newBot)])
    #expect(offers("/nothing-like-it").isEmpty)
    #expect(offers("no /new").isEmpty, "only where the message begins")
    #expect(taking(.command(.newBot), "/bot") == "/new-bot ")
    #expect(taking(.command(.used), "/u") == "/used")
}

@Test func aCommandOffersWhatGoesAfterIt() {
    #expect(offers("/memory ") == bots.map(Offer.bot))
    #expect(offers("/memory @de") == [.bot("developer"), .bot("designer")])
    #expect(offers("/board ") == projects.map(Offer.project))
    #expect(offers("/board mobile t") == [.project("mobile till")])
    #expect(taking(.project("mobile till"), "/board mobile t") == "/board mobile till")
    #expect(offers("/board shop").isEmpty)
    #expect(offers("/new-project a shop for mugs").isEmpty)
}

@Test func anAtListsTheBotsAnywhere() {
    #expect(offers("Ask @d") == [.bot("developer"), .bot("designer")])
    #expect(taking(.bot("developer"), "Ask @d") == "Ask @developer ")
    let named = Offers(for: "@dev", bots: ["ios-developer", "developer", "lead"], projects: [])
    #expect(named?.items == [.bot("developer"), .bot("ios-developer")])
    #expect(offers("@").count == bots.count)
    #expect(offers("@qa").isEmpty && offers("@qa ").isEmpty && offers("mail me@home").isEmpty)
}

@Test func whatIsSentIsACommandOrAMessage() {
    let read = { Called.read($0, bots: bots, projects: projects) }
    #expect(read("Hello") == nil && read(" /used") == nil && read("/Users/me/x.txt is broken") == nil)
    #expect(read("/used") == .success(Called(.used)))
    #expect(read("/new-project a shop\nfor mugs ") == .success(Called(.newProject, "a shop\nfor mugs")))
    #expect(read("/new-bot") == .failure(.needs(.newBot, "what it should do")))
    #expect(read("/memory @qa ") == .success(Called(.memory, "qa")))
    #expect(read("/memory nobody") == .failure(.needs(.memory, "which bot")))
    #expect(read("/board mobile till") == .success(Called(.board, "mobile till")))
    #expect(read("/quit") == .failure(.unknown("quit")))
}

/// Nothing is sent to a bot by mistake: what begins with `/` and isn't known
/// is said to be so.
@Test func everyCommandSaysWhatItDoes() {
    for command in Command.allCases {
        #expect(command.about(lead: "lead").count > 10)
        #expect(command.about(lead: "lead").count < 80, "one line")
    }
}
