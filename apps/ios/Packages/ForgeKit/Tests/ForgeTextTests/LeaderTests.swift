import Testing

@testable import ForgeText
@testable import ForgeWire

/// Called by its id, whatever its file calls it.
let lead = bot("lead", "Travis")

private func bot(_ id: String, _ name: String) -> BotInfo {
    BotInfo(id: id, name: name, description: "", face: Face(shape: 0, hue: 0))
}

private func project(
    _ name: String, about: String = "", bots: [String] = [], answers: String? = "lead",
    open: Int = 0, main: Bool = false
) -> ProjectInfo {
    ProjectInfo(
        name: name, about: about, bots: bots, answers: answers, open: open, waits: false, lastAtMs: 0,
        quiet: false, main: main)
}

@Test func theMainProjectSaysWhoLeads() {
    let qa = bot("qa", "qa")
    let projects = [project("faq", answers: "qa"), project("shop", main: true)]
    #expect(Leader(projects: projects, bots: [qa, lead]) == .bot(lead))
    #expect(Leader(projects: nil, bots: [lead]) == .unknown)
    #expect(Leader(projects: projects, bots: nil) == .unknown)
    // One of the two lists is older than the other: it isn't guessed.
    #expect(Leader(projects: projects, bots: [qa]) == .unknown)
    #expect(Leader(projects: [project("shop", answers: nil, main: true)], bots: [qa]) == .nobody)
}

@Test func theLeadIsCalledByItsId() {
    let leaders: [Leader] = [.bot(lead), .bot(bot("a\u{202E}b", "x")), .unknown, .nobody]
    #expect(leaders.map(\.called) == ["lead", "a⟨U+202E⟩b", "the lead", nil])
}

/// The factory's chat, also by the lead's id, and no bot's or project's.
@Test func everyonesChatAndTheLeadsOwnAreOne() {
    let places = ["all", "@lead", "@qa", "csv-export", "#62"]
    let isChat = { (leader: Leader) in places.map(leader.isChat) }
    let chat = { (leader: Leader) in places.map(leader.chat) }
    #expect(isChat(.bot(lead)) == [true, true, false, false, false])
    #expect(isChat(.nobody) == [true, false, false, false, false])
    #expect(
        chat(.bot(lead))
            == ["the factory's chat", "the factory's chat", "@qa", "csv-export", "#62"])
    for leader in [Leader.unknown, .nobody] {
        #expect(chat(leader) == ["the factory's chat", "@lead", "@qa", "csv-export", "#62"])
    }
    #expect(
        ["all", "shop", "#62"].map(Leader.nobody.at)
            == ["in the factory's chat", "in shop", "on #62"])
}

@Test func aProjectSaysWhatsLeftAndWhatItsAbout() {
    #expect([0, 1, 3].map { project("x", open: $0).left } == [nil, "1 card left", "3 cards left"])
    #expect(project("x", about: "\n  Find an  order.\nMore").start == "Find an order.")
    #expect(project("x", about: "```\nls\n```\n## **Find** an [order](http://x.y)\nMore").start == "Find an order")
    #expect(project("x", about: " \n").start == nil)
}

@Test func theRowOfAProjectsInstructionsHasNoMarks() {
    let about = "**One**\nline.\n\n \t\nTwo\u{202E}.\r\n\r\n- a\n- `b`\n"
    #expect(project("x", about: about).words == "One line. Two⟨U+202E⟩. a b")
    #expect(project("x", about: " \n").words == "")
    // The row is the only way to them, so code alone still has one.
    #expect(project("x", about: "```\nls\n```").words == "``` ls ```")
}

@Test func aProjectsBotsAreItsOwnAndTheLeadFirst() {
    let bots = ["developer", "lead", "qa"]
    #expect(project("x", bots: bots).team(.bot(lead)) == ["lead", "developer", "qa"])
    #expect(project("x", bots: ["qa"]).team(.bot(lead)) == ["lead", "qa"])
    #expect(project("x", bots: ["qa"]).team(.nobody) == ["qa"])
}
