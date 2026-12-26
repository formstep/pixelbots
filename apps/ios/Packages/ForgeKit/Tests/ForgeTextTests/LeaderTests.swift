import Testing

@testable import ForgeText
@testable import ForgeWire

let travis = bot("lead", "Travis")

private func bot(_ id: String, _ name: String) -> BotInfo {
    BotInfo(id: id, name: name, description: "", status: .known(.idle))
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
    #expect(Leader(projects: projects, bots: [qa, travis]) == .bot(travis))
    #expect(Leader(projects: nil, bots: [travis]) == .unknown)
    #expect(Leader(projects: projects, bots: nil) == .unknown)
    // One of the two lists is older than the other: it isn't guessed.
    #expect(Leader(projects: projects, bots: [qa]) == .unknown)
    #expect(Leader(projects: [project("shop", answers: nil, main: true)], bots: [qa]) == .nobody)
}

@Test func theLeadIsCalledByItsNameAndTheOthersByTheirIds() {
    let hidden = Leader.bot(bot("lead", "Tra\u{202E}vis"))
    #expect(Leader.bot(travis).shown("lead") == "Travis")
    #expect(Leader.bot(travis).shown("qa") == "qa")
    #expect(Leader.unknown.shown("lead") == "lead")
    #expect(hidden.shown("lead") == "Tra⟨U+202E⟩vis")
    let leaders: [Leader] = [.bot(travis), .unknown, .nobody]
    #expect(leaders.map(\.called) == ["Travis", "the lead", nil])
}

/// The lead's chat, also by the lead's id, and no bot's or project's.
@Test func everyonesChatAndTheLeadsOwnAreOne() {
    let places = ["all", "@lead", "@qa", "csv-export", "#62"]
    let isChat = { (leader: Leader) in places.map(leader.isChat) }
    let chat = { (leader: Leader) in places.map(leader.chat) }
    #expect(isChat(.bot(travis)) == [true, true, false, false, false])
    #expect(isChat(.nobody) == [true, false, false, false, false])
    #expect(
        chat(.bot(travis)) == ["Travis's chat", "Travis's chat", "@qa", "#csv-export", "#62"])
    #expect(chat(.unknown) == ["the lead's chat", "@lead", "@qa", "#csv-export", "#62"])
    #expect(chat(.nobody) == ["#all", "@lead", "@qa", "#csv-export", "#62"])
}

@Test func aProjectSaysWhatsLeftAndWhatItsAbout() {
    #expect([0, 1, 3].map { project("x", open: $0).left } == [nil, "1 card left", "3 cards left"])
    #expect(project("x", about: "\n  Find an  order.\nMore").start == "Find an order.")
    #expect(project("x", about: " \n").start == nil)
}

@Test func aProjectsInstructionsAreItsParagraphs() {
    let about = "One\nline.\n\n \t\nTwo\u{202E}.\r\n\r\n- a\n- b\n"
    #expect(project("x", about: about).paragraphs == ["One\nline.", "Two⟨U+202E⟩.", "- a\n- b"])
    #expect(project("x", about: " \n").paragraphs == [])
}

@Test func aProjectsBotsAreItsOwnAndTheLeadFirst() {
    let bots = ["developer", "lead", "qa"]
    #expect(project("x", bots: bots).team(.bot(travis)) == ["Travis", "developer", "qa"])
    #expect(project("x", bots: ["qa"]).team(.bot(travis)) == ["Travis", "qa"])
    #expect(project("x", bots: ["qa"]).team(.nobody) == ["qa"])
}
