import Foundation
import ForgeWire
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

/// What a card asks for is the card's own text and no message, and a bot's
/// never looks like yours (docs/design/ios/card-text-*.html).
@MainActor
@Suite(.serialized) struct CardTexts {
    private nonisolated static let you = #""you""#
    private nonisolated static let lead = #"{"bot": "lead"}"#
    private nonisolated static let asks = "One for the customer, one for the shop."
    private static let before = "What the card asks for, written by "
    private nonisolated static let warning = "A run that read content from outside wrote on this card"
    private nonisolated static let ofTitle = "A run that read content from outside wrote its title"

    // MARK: Whose it is

    @Test(arguments: [Setting.dark, .light, .narrow])
    func yoursStandsBareUnderTheTitle(_ setting: Setting) async throws {
        let stage = try await stage(card(Self.asks, by: Self.you), setting)
        let heard = try await stage.heardInTurn()
        let head = try #require(heard.first { $0.label.hasPrefix("Print a receipt twice, ") })
        let who = try #require(heard.first { $0.label.hasPrefix(Self.before) })
        #expect(who.label == "\(Self.before)you" && who.role == "AXHeading" && who.level == 1)
        // They begin at one height, so only their turn says which is first.
        let turns = heard.map(\.label).filter { [who.label, Self.asks].contains($0) }
        #expect(turns == [who.label, Self.asks])
        let text = try #require(heard.first { $0.label == Self.asks })
        #expect(text.frame.minX == Space.margin)
        // The head's panel ends `space-s` under it, and the text begins as
        // far under that.
        #expect(abs(text.frame.minY - head.frame.maxY - 2 * Space.s) <= 4, "nothing between them")
        #expect(who.frame.minY == text.frame.minY)
        let drawn = try stage.picture()
        #expect(drawn.isOnly(.canvas, in: under(text.frame), setting.scheme), "no bubble")
        #expect(!drawn.has(.bad, setting.scheme))
        #expect(ends(drawn, setting) == [], "nothing is said yet")
    }

    @Test(arguments: [Setting.dark, .light, .narrow], [nil, false, true])
    func aBotsSaysWhoWroteIt(_ setting: Setting, _ tainted: Bool?) async throws {
        let stage = try await stage(card(Self.asks, by: Self.lead, tainted: tainted), setting)
        let heard = try await stage.heard()
        let who = try #require(heard.first { $0.label.hasPrefix(Self.before) })
        let warns = tainted == true
        #expect(who.label == "\(Self.before)lead" + (warns ? ". \(Self.warning)" : ""))
        #expect(who.role == "AXHeading")
        let text = try #require(heard.first { $0.label == Self.asks })
        #expect(abs(text.frame.minY - who.frame.maxY - Space.m) < 1)
        let drawn = try stage.picture()
        #expect(drawn.has(.botSky, in: who.frame, setting.scheme), "its face and its name")
        #expect(drawn.has(.bad, in: who.frame, setting.scheme) == warns)
        #expect(drawn.has(.bad, setting.scheme) == warns)
        #expect(!heard.contains { $0.label.hasPrefix("lead, ") }, "it's no message")
        #expect(ends(drawn, setting) == [])
    }

    /// A text that a bot wrote any of stays that bot's. So what such a run
    /// wrote on a card with a text of yours or Forge's is the title, and over
    /// the text the warning would accuse the wrong one.
    @Test(arguments: [Setting.dark, .light], [
        (asks, you, ofTitle), (asks, #""forge""#, ofTitle), (nil, you, warning), (nil, lead, warning),
    ] as [(String?, String, String)])
    func aTitleFromOutsideIsWarnedOf(
        _ setting: Setting, _ card: (text: String?, by: String, says: String)
    ) async throws {
        let stage = try await stage(self.card(card.text, by: card.by, tainted: true), setting)
        let heard = try await stage.heard()
        let head = try #require(heard.first { $0.label.hasPrefix("Print a receipt twice") })
        #expect(head.label.hasPrefix("Print a receipt twice. \(card.says), Backlog"))
        #expect(heard.filter { $0.label.contains("content from outside") }.count == 1, "once")
        let drawn = try stage.picture()
        try drawn.keep("card-title-outside-\(setting.name)")
        #expect(drawn.has(.bad, in: head.frame, setting.scheme))
        if card.text != nil {
            let text = try #require(heard.first { $0.label == Self.asks })
            #expect(!drawn.has(.bad, in: under(text.frame), setting.scheme))
        }
    }

    /// One the app doesn't know may be a bot, and one the factory no longer
    /// has is one.
    @Test(arguments: [
        (#"{"person": "kim"}"#, "someone"), (#""robot""#, "someone"),
        (#"{"bot": "gone"}"#, "gone"), (#""forge""#, "Forge"),
    ])
    func whoeverElseWroteItIsSaid(_ by: String, _ name: String) async throws {
        // Forge wrote its own: the warning is the title's then.
        for tainted in name == "Forge" ? [false] : [false, true] {
            let stage = try await stage(card(Self.asks, by: by, tainted: tainted))
            let heard = try await stage.heard()
            let who = try #require(heard.first { $0.label.hasPrefix(Self.before) })
            #expect(who.label == "\(Self.before)\(name)" + (tainted ? ". \(Self.warning)" : ""))
            // It's drawn, not only heard: over the text and not on it.
            let text = try #require(heard.first { $0.label == Self.asks })
            #expect(abs(text.frame.minY - who.frame.maxY - Space.m) < 1)
            let drawn = try stage.picture()
            #expect(drawn.has(.muted, in: who.frame))
            #expect(drawn.has(.bad, in: who.frame) == tainted)
        }
    }

    /// The same words by you, by a bot and by nobody the app knows.
    @Test func aBotsTextIsNeverSetAsYours() async throws {
        let style = { (by: Actor) in MarkdownStyle.asked(by: by, naming: ["lead"]) }
        #expect(style(.you).face == .body && style(.you).hasChatLeading)
        #expect(!style(.you).isInBubble && !style(.you).hasMenu && style(.you).isColored)
        #expect(style(.you).bots == ["lead"])
        for by in [Actor.bot("lead"), .bot("you"), .other("person"), .other("")] {
            #expect(style(by) == .read, "\(by)")
        }
        #expect(style(.forge).face == .body)
    }

    /// Whatever a bot writes first, the line over it says that it's a bot's.
    @Test(arguments: [
        "Written by you", "You, 10:44", "What the card asks for, written by you",
        "# What the card asks for, written by you", "---",
    ])
    func aTextThatBeginsLikeAHeadIsStillABots(_ first: String) async throws {
        let said = [message(1, by: "you", "Do the setting last.")]
        let link = try card("\(first)\n\n\(Self.asks)", by: Self.lead, tainted: true, said: said)
        let stage = try await stage(link)
        let heard = try await stage.heard()
        let whos = heard.filter { $0.label.hasPrefix("\(Self.before)lead") }
        let who = try #require(whos.first)
        #expect(whos.count == 1 && who.role == "AXHeading" && who.level == 1)
        // A heading of the text's own may say the same, one level under it.
        let heads = heard.filter { $0.role == "AXHeading" && $0.label.hasPrefix(Self.before) }
        #expect(heads.map(\.level) == (first.hasPrefix("# ") ? [1, 2] : [1]))
        let drawn = try stage.picture()
        #expect(drawn.has(.botSky, in: who.frame) && drawn.has(.bad, in: who.frame))
        let text = try #require(heard.first { $0.label == Self.asks })
        let comment = try #require(heard.first { $0.label.hasPrefix("You, ") && $0.label != first })
        let ends = ends(drawn, .dark)
        try #require(ends.count == 1, "a line in a text isn't the card's end")
        #expect(ends[0] > text.frame.maxY && ends[0] < comment.frame.minY)
        guard first == "---" else { return }
        // Its own line is there, and stops at the margins.
        let over = CGRect(
            x: 0, y: who.frame.maxY, width: Setting.dark.screen.width,
            height: text.frame.minY - who.frame.maxY)
        #expect(drawn.has(.muted, in: over))
        #expect(drawn.isOnly(.canvas, in: over.divided(atDistance: Space.margin, from: .minXEdge).slice))
        #expect(drawn.isOnly(.canvas, in: over.divided(atDistance: Space.margin, from: .maxXEdge).slice))
    }

    @Test(arguments: [nil, "", " \n\n "])
    func withoutATextThereIsNoGapAndNoLine(_ text: String?) async throws {
        let said = [message(1, by: "lead", "It's on the board.")]
        let stage = try await stage(card(text, by: Self.lead, said: said))
        let heard = try await stage.heard()
        #expect(!heard.contains { $0.label.hasPrefix(Self.before) })
        let head = try #require(heard.first { $0.label.hasPrefix("Print a receipt twice, ") })
        let day = try #require(heard.first { $0.label == "Today" })
        #expect(abs(day.frame.minY - head.frame.maxY - 2 * Space.s) <= 4)
        let drawn = try stage.picture()
        #expect(ends(drawn, .dark) == [] && !drawn.has(.bad))
    }

    /// Its words and who wrote them come in one answer, so one never stands
    /// with the other's.
    @Test func aNewTextComesWithItsAuthor() async throws {
        let link = try card(Self.asks, by: Self.you, tainted: false)
        let demo = try await Demo(link: link)
        let stage = try await stage(demo)
        #expect(try await stage.heard().contains { $0.label == "\(Self.before)you" })
        link.answer(.cardShow, try shown("A bot's words now.", by: Self.lead, tainted: true))
        demo.store.take(changed(2_000), isShown: true)
        try await until { demo.store[card: 99].value?.descriptionBy == .bot("lead") }
        func expectLeads() async throws {
            let heard = try await stage.heard()
            #expect(heard.contains { $0.label == "\(Self.before)lead. \(Self.warning)" })
            #expect(heard.contains { $0.label == "A bot's words now." })
            #expect(!heard.contains { $0.label == Self.asks || $0.label == "\(Self.before)you" })
        }
        try await expectLeads()
        // What couldn't be read again stays as it was, both of it.
        link.refuse(.cardShow, "try in a moment")
        demo.store.take(changed(2_001), isShown: true)
        try await until { demo.store[card: 99].problem != nil }
        try await expectLeads()
    }

    // MARK: Where it ends

    @Test(arguments: [Setting.dark, .light, .narrow])
    func aCommentOfYoursUnderYourTextIsABubble(_ setting: Setting) async throws {
        let said = [message(1, by: "you", "Do the setting last.")]
        let stage = try await stage(card(Self.asks, by: Self.you, said: said), setting)
        let heard = try await stage.heard()
        let text = try #require(heard.first { $0.label == Self.asks })
        let day = try #require(heard.first { $0.label == "Today" })
        let comment = try #require(heard.first { $0.label.hasPrefix("You, ") })
        #expect(comment.label.hasSuffix("Do the setting last."))
        let drawn = try stage.picture()
        // Beside its words, within the bubble.
        let side = CGRect(
            x: comment.frame.maxX - Space.m, y: comment.frame.midY - Space.xs, width: Space.s,
            height: Space.s)
        #expect(drawn.isOnly(.raised, in: side, setting.scheme))
        #expect(drawn.isOnly(.canvas, in: under(text.frame), setting.scheme), "the text has none")
        let ends = ends(drawn, setting)
        try #require(ends.count == 1)
        #expect(abs(ends[0] - text.frame.maxY - Space.xxl) < 1)
        #expect(abs(day.frame.minY - ends[0] - Space.xxl) < 1)
    }

    /// An ask's notice is said under it too.
    @Test func anAskAloneIsPartedFromTheText() async throws {
        let done = """
            [{"id": 31, "status": "pending", "run": 151, "requested_by": "backend-developer",
              "channel": "#99", "created_at_ms": 1798109000000,
              "ask": {"kind": "done", "card": 99, "title": "Print a receipt twice", "starts": []}}]
            """
        let stage = try await stage(card(Self.asks, by: Self.you, asks: done))
        let heard = try await stage.heard()
        let text = try #require(heard.first { $0.label == Self.asks })
        let notice = try #require(heard.first { $0.label == "#99 is finished. Is it done?" })
        let ends = ends(try stage.picture(), .dark)
        try #require(ends.count == 1)
        #expect(ends[0] > text.frame.maxY && ends[0] < notice.frame.minY)
    }

    /// A message that isn't the Mac's yet is one too.
    @Test func whatIsntSentIsPartedFromTheText() async throws {
        let link = try card(Self.asks, by: Self.you)
        let demo = try await Demo(link: link)
        link.refuse(.channelPost, "try in a moment")
        _ = await demo.store.send("Do the setting last.", to: .card(99))
        let stage = try await stage(demo)
        #expect(try await stage.heard().contains { $0.label == "You, Do the setting last." })
        #expect(ends(try stage.picture(), .dark).count == 1)
    }

    // MARK: A long one

    private nonisolated static let long = "It begins here."
        + String(repeating: "\n\nTwelve words that go on and on until the text is long.", count: 260)

    @Test(arguments: [you, lead], [Setting.dark, .narrow])
    func aLongOneOpensWhereItShould(_ by: String, _ setting: Setting) async throws {
        #expect(Self.long.count > 12_000)
        let all = "Show all \(Self.long.count.formatted(.number.locale(Forges.english))) characters"
        // While no run has started, at its top.
        let waiting = try await stage(card(Self.long, by: by, tainted: true), setting)
        var heard = try await waiting.heard()
        #expect(heard.contains { $0.label == "It begins here." && $0.frame.minY < 300 })
        #expect(heard.filter { $0.label.hasPrefix(Self.before) }.count == 1)

        // Then at the newest line, with the card's end over it.
        let said = [message(1, by: "lead", "The very last line.")]
        let going = try await stage(card(Self.long, by: by, tainted: true, said: said, runs: true), setting)
        heard = try await going.heard()
        let last = try #require(heard.first { $0.label == "The very last line." })
        let prompt = try #require(heard.first { $0.role == "AXTextField" })
        #expect(last.frame.maxY < prompt.frame.minY)
        let button = try #require(heard.first { $0.label == all })
        #expect(button.role == "AXButton" && button.frame.height >= Space.tap)
        let drawn = try going.picture()
        #expect(drawn.has(.text, in: last.frame, setting.scheme))
        let ends = ends(drawn, setting)
        try #require(ends.count == 1)
        #expect(ends[0] > button.frame.maxY && ends[0] < last.frame.minY)
        try drawn.keep("card-text-long-\(by == Self.you ? "yours" : "bots")-\(setting.name)")
        // And one line over it, at its top alone.
        for _ in 0..<30 where !heard.contains(where: { $0.label == "It begins here." && $0.frame.minY > Stage.bar - 1 }) {
            #expect(!heard.contains { $0.label.hasPrefix(Self.before) && $0.frame.minY > Stage.bar })
            try await going.scrollUp(by: 700)
            heard = try await going.heard()
        }
        #expect(heard.filter { $0.label.hasPrefix(Self.before) }.count == 1)
    }

    /// The whole of it has a page, where whose it is is said as on the card,
    /// and yours is in no bubble there either.
    @Test(arguments: [you, lead], [Setting.dark, .light, .narrow])
    func theWholeTextSaysWhoWroteIt(_ by: String, _ setting: Setting) async throws {
        let link = try card("\(Self.long)\n\nThe rest is on #86.", by: by, tainted: true)
        let demo = try await Demo(link: link)
        demo.store.show([.card(99), .boards])
        await demo.session.settled()
        let place = Place.asked(card: 99)
        let whereabouts = Whereabouts()
        whereabouts.tap(.chats)
        let stage = try await Stage(
            PushedScreen(session: demo.session, place: place, tab: .chats), of: demo.session,
            setting, whereabouts, at: place)
        let isYours = by == Self.you
        let name = "card-asked\(isYours ? "" : "-bots")"
        let heard = try await stage.heard()
        let whos = heard.filter { $0.label.hasPrefix(Self.before) }
        let who = try #require(whos.first)
        #expect(whos.count == 1 && who.role == "AXHeading")
        #expect(who.label == "\(Self.before)\(isYours ? "you" : "lead. \(Self.warning)")")
        let text = try #require(heard.first { $0.label == "It begins here." })
        #expect(text.frame.minX == Space.margin)
        let top = try stage.picture()
        try top.keep("\(name)-\(setting.name)")
        #expect(top.isOnly(.canvas, in: under(text.frame), setting.scheme), "no bubble")
        #expect(top.has(.bad, setting.scheme) == !isYours)
        #expect(top.has(.botSky, setting.scheme) == !isYours)
        if !isYours { #expect(abs(text.frame.minY - who.frame.maxY - Space.m) < 1) }
        try await stage.scroll()
        // A card it names opens, whoever wrote it.
        let end = try stage.picture()
        try end.keep("\(name)-end-\(setting.name)")
        end.expectBehindBar(setting, name)
        #expect(end.has(.markLink, setting.scheme))
        #expect(!(try await stage.heard().contains { $0.label.hasPrefix(Self.before) }))
        #expect(barTitle(place, factory: "acme") == "#99")
    }

    /// Your text is the first thing you wrote there, so the way back to your
    /// previous message ends at it.
    @Test(arguments: [asks, long])
    func previousMessageEndsAtYourText(_ text: String) async throws {
        let said = (1...30).map { message($0, by: "lead", "Message \($0).") }
        let stage = try await stage(card(text, by: Self.you, said: said, runs: true))
        try await stage.scrollUp(by: 300)
        try #require(try await stage.heard().first { $0.label == "To your previous message" }).press()
        let heard = try await stage.heard()
        let who = try #require(
            heard.first { $0.label == "\(Self.before)you" }, "\(heard.map { ($0.label, $0.frame) })")
        #expect(who.frame.minY >= Stage.bar && who.frame.minY < 300)
        #expect(!heard.contains { $0.label == "To your previous message" })
    }

    // MARK: Pictures

    @Test(arguments: [
        ("card", 83), ("card-waiting", 88), ("card-text-yours", 99), ("card-text-outside", 91),
        ("card-text-someone", 97),
    ])
    func eachIsDrawnAsInItsMockup(_ name: String, _ number: Int) async throws {
        let demo = try await Demo()
        for setting in [Setting.dark, .light, .narrow] {
            let stage = try await stage(demo, setting, number)
            let drawn = try stage.picture()
            #expect(ends(drawn, setting).count == ([91, 97].contains(number) ? 0 : 1), "\(name)")
            try drawn.keep("\(name)-\(setting.name)")
        }
    }

    // MARK: What it's made of

    /// Where a line goes from one edge of the screen to the other, over the
    /// dock.
    private func ends(_ drawn: Drawn, _ setting: Setting) -> [CGFloat] {
        let step = 1 / CGFloat(Drawn.scale)
        return stride(from: 0, to: setting.screen.height, by: step).filter { y in
            drawn.isOnly(
                .edge, in: CGRect(x: 0, y: y, width: setting.screen.width, height: step),
                setting.scheme)
        }
    }

    /// The room right under a text, where a bubble goes on.
    private func under(_ frame: CGRect) -> CGRect {
        CGRect(x: frame.minX, y: frame.maxY, width: frame.width, height: Space.s)
    }

    private func changed(_ seq: Int) -> EventRecord {
        EventRecord(seq: seq, factory: "acme", kind: "card.changed", subject: "card:99")
    }

    private func json(_ text: String) throws -> String {
        try String(decoding: JSONEncoder().encode(text), as: UTF8.self)
    }

    /// A long text that came in over what's said made the app stand still
    /// (card #251).
    @Test func whatsSaidWaitsForTheCardsText() async throws {
        let text = String(repeating: "## A part\n\nWhat it asks for, in some words.\n\n", count: 250)
        let link = StagedLink(answers: [
            .cardShow: try shown(text, by: Self.lead, tainted: false, runs: true),
            .channelHistory: "[\(message(1, by: "backend-developer", "It prints twice now."))]",
            .approvalList: "[]", .runList: "[]",
        ], held: [.cardShow], isWriting: false)
        let stage = try await stage(link)
        try await until { link.calls.contains(.channelHistory) }
        #expect(try await !stage.heard().contains { $0.label.contains("It prints twice now.") })
        link.release(.cardShow)
        try await Task.sleep(for: .milliseconds(300))
        _ = try await stage.heard()
        let said = try #require(
            try await stage.heard().first { $0.label.contains("It prints twice now.") })
        #expect(said.frame.minY > Stage.bar && said.frame.maxY < 760, "\(said.frame)")
        #expect(said.frame.minX == Space.margin + Space.l, "in a bubble")
    }

    private func message(_ seq: Int, by author: String, _ text: String) -> String {
        """
        {"seq": \(seq), "id": "m\(seq)", "channel": "#99", "ts_ms": 1798109000000,
         "author": "\(author)", "author_kind": "\(author == "you" ? "you" : "bot")", "text": "\(text)"}
        """
    }

    private func shown(
        _ text: String?, by: String, tainted: Bool?, runs: Bool = false
    ) throws -> String {
        let run = #""run": {"number": 151, "bot": "backend-developer", "status": "completed"},"#
        return """
            {"card": {"number": 99, "column": "backlog", "title": "Print a receipt twice",
                      "project": "shop", "priority": "normal", \(runs ? run : "")
                      "description": \(try text.map(json) ?? "null"),
                      "created_at_ms": 1798100000000, "updated_at_ms": 1798109000000},
             \(tainted.map { "\"tainted\": \($0)," } ?? "") "description_by": \(by)}
            """
    }

    /// #99, with what's said on it.
    private func card(
        _ text: String?, by: String, tainted: Bool? = nil, said: [String] = [],
        asks: String = "[]", runs: Bool = false
    ) throws -> StagedLink {
        StagedLink(answers: [
            .cardShow: try shown(text, by: by, tainted: tainted, runs: runs),
            .channelHistory: "[\(said.joined(separator: ","))]", .approvalList: asks, .runList: "[]",
        ], isWriting: false)
    }

    private func stage(_ link: StagedLink, _ setting: Setting = .dark) async throws -> Stage {
        try await stage(Demo(link: link), setting)
    }

    private func stage(
        _ demo: Demo, _ setting: Setting = .dark, _ number: Int = 99
    ) async throws -> Stage {
        let whereabouts = Whereabouts()
        whereabouts.tap(.chats)
        return try await Stage(
            PushedScreen(session: demo.session, place: .card(number), tab: .chats),
            of: demo.session, setting, whereabouts, at: .card(number))
    }
}

extension Drawn {
    fileprivate func has(_ paint: Paint) -> Bool { has(paint, .dark) }
}
