import Testing

@testable import ForgeText
@testable import ForgeWire

private func message(
    _ kind: AuthorKind, _ text: String, by author: String = "", _ approval: ApprovalNotice? = nil
) -> MessageInfo {
    MessageInfo(author: author, authorKind: .known(kind), text: text, approval: approval)
}

private func shown(_ messages: MessageInfo...) -> String? {
    newest(of: messages)
}

@Test func theNewestMessageSaysWhoWroteItAndHowItBegins() {
    let yours = message(.you, "Semicolons,\nnot commas. Really.", by: "you")
    let leads = message(.bot, "I put it on #61. More.", by: "lead")
    let qas = message(.bot, "\u{202E}Tested.", by: "qa")
    #expect(shown(yours, leads) == "lead: I put it on #61.")
    #expect(shown(leads, yours) == "You: Semicolons, not commas.", "a line's end isn't a sentence's")
    #expect(shown(leads, qas) == "qa: ⟨U+202E⟩Tested.")
    let marked = message(.bot, "## Done\n- **It's in**, see `a.rs`. More.", by: "qa")
    #expect(shown(leads, marked) == "qa: It's in, see a.rs.")
    let code = message(.bot, "```sh\ncargo test\n```", by: "qa")
    #expect(shown(leads, code) == "qa: cargo test", "never an older message instead")
    #expect(shown() == nil)
}

@Test func whatForgeWroteIsSaidOnlyWhereNobodyElseDid() {
    let done = message(.forge, "#58 done · developer")
    let asks = message(.forge, "qa asks you", ApprovalNotice(asks: .init(id: 1, what: "x")))
    let answered = message(.forge, "you allowed it", ApprovalNotice())
    let yours = message(.you, "Thanks.", by: "you")
    #expect(shown(yours, done) == "You: Thanks.")
    #expect(shown(done, asks) == "#58 done · developer", "the notice of an ask is never said")
    #expect(shown(done, answered) == "you allowed it")
    #expect(shown(asks) == nil)
}

@Test func whatThisAppDoesntKnowIsntGuessed() {
    let strange = MessageInfo(author: "x", authorKind: .other("robot"), text: "Beep")
    let shell = message(.shell, "secret output")
    #expect(shown(message(.you, "Hi."), strange, shell) == "You: Hi.")
    #expect(shown(strange, shell) == nil)
}
