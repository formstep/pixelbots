import Testing

@testable import ForgeText
@testable import ForgeWire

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
    #expect(offers("About #83 @de") == [.bot("developer"), .bot("designer")])
    #expect(taking(.bot("developer"), "About #83 @de") == "About #83 @developer ")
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
    #expect(read("/install https://x.test/t.git ") == .success(Called(.install, "https://x.test/t.git")))
    #expect(read("/install") == .success(Called(.install)) && read("/used today") == .success(Called(.used)))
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

private func bot(_ id: String, proposes: Bool, bots: Bool? = nil) -> BotInfo {
    BotInfo(
        id: id, name: id, description: "", face: Face(shape: 0, hue: 0),
        proposesProjects: proposes ? true : nil,
        proposesBots: bots ?? proposes ? true : nil)
}

@Test func aProjectIsAskedForInTheLeadsChat() {
    let bots = [bot("developer", proposes: true), bot("lead", proposes: true)]
    let asks = { (command: Command, words: String, bots: [BotInfo]) in
        Called(command, words).asks(bots: bots, lead: "lead")
    }
    #expect(asks(.newProject, "a shop", bots) == .success("New project: a shop"))
    #expect(asks(.newBot, "tests it", bots) == .success("New bot: tests it"))
    // Else the bot that's named would be asked.
    #expect(
        asks(.newProject, "a shop with @developer", bots)
            == .success("@lead New project: a shop with @developer"))
    // The lead may not, and another may.
    let other = [bot("lead", proposes: false), bot("planner", proposes: true)]
    #expect(asks(.newProject, "a shop", other) == .success("@planner New project: a shop"))
    #expect(asks(.newProject, "a shop", [bot("lead", proposes: false)]) == .failure(.init(rule: "projects")))
    // Each has a rule of its own.
    let apart = [bot("lead", proposes: true, bots: false), bot("planner", proposes: false, bots: true)]
    #expect(asks(.newProject, "a shop", apart) == .success("New project: a shop"))
    #expect(asks(.newBot, "tests it", apart) == .success("@planner New bot: tests it"))
    let refused = asks(.newBot, "tests it", [bot("lead", proposes: true, bots: false)])
    #expect(refused == .failure(.init(rule: "bots")))
    #expect(asks(.waiting, "", bots) == nil)
}
