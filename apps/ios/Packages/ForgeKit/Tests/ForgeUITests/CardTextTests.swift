import Foundation
import ForgeWire
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

/// The original request on the work page is not a message or a bubble.
@MainActor @Suite(.serialized) struct CardTexts {
    private nonisolated static let you = #""you""#
    private nonisolated static let lead = #"{"bot": "lead"}"#
    private nonisolated static let asks = "One for the customer, one for the shop."
    private static let before = "What the card asks for, written by "
    private nonisolated static let warning = "A run that read content from outside wrote on this card"
    private nonisolated static let ofTitle = "A run that read content from outside wrote its title"

    @Test(arguments: [Setting.dark, .light])
    func yoursStandsBareUnderTheTitle(_ setting: Setting) async throws {
        let stage = try await stage(card(Self.asks, by: Self.you), setting)
        let heard = try await stage.heardInTurn()
        let head = try #require(heard.first { $0.label == "Print a receipt twice" })
        let who = try #require(heard.first { $0.label.hasPrefix(Self.before) })
        #expect(who.label == "\(Self.before)you" && who.role == "AXHeading" && who.level == 1)
        #expect(heard.map(\.label).filter { [who.label, Self.asks].contains($0) } == [who.label, Self.asks])
        let text = try #require(heard.first { $0.label == Self.asks })
        #expect(text.frame.minX == Phone.pageInset)
        #expect(text.frame.minY > head.frame.maxY)
        #expect(who.frame.minY == text.frame.minY)
        let drawn = try stage.picture()
        #expect(drawn.isOnly(.canvas, in: under(text.frame), setting.scheme), "no bubble")
        #expect(!drawn.has(.bad, setting.scheme))
    }

    @Test(arguments: [Setting.dark, .light], [nil, false, true])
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
        #expect(drawn.has(.botSky, in: who.frame, setting.scheme))
        #expect(drawn.has(.bad, in: who.frame, setting.scheme) == warns)
        #expect(drawn.has(.bad, setting.scheme) == warns)
        #expect(!heard.contains { $0.label.hasPrefix("lead, ") }, "it's no message")
    }

    @Test(arguments: [Setting.dark, .light], [
        (asks, you, ofTitle), (asks, #""forge""#, ofTitle), (nil, you, warning), (nil, lead, warning),
    ] as [(String?, String, String)])
    func aTitleFromOutsideIsWarnedOf(
        _ setting: Setting, _ card: (text: String?, by: String, says: String)
    ) async throws {
        let stage = try await stage(self.card(card.text, by: card.by, tainted: true), setting)
        let heard = try await stage.heard()
        let head = try #require(heard.first { $0.label == "Print a receipt twice" })
        let warning = try #require(heard.first { $0.label == card.says })
        #expect(warning.frame.minY >= head.frame.maxY)
        #expect(heard.filter { $0.label.contains("content from outside") }.count == 1, "once")
        let drawn = try stage.picture()
        try drawn.keep("card-title-outside-\(setting.name)")
        let marked = CGRect(x: Phone.pageInset, y: warning.frame.minY,
                            width: warning.frame.maxX - Phone.pageInset, height: warning.frame.height)
        #expect(drawn.has(.bad, in: marked, setting.scheme))
        if card.text != nil {
            let text = try #require(heard.first { $0.label == Self.asks })
            #expect(!drawn.has(.bad, in: under(text.frame), setting.scheme))
        }
    }

    @Test(arguments: [
        (#"{"person": "kim"}"#, "someone"), (#""robot""#, "someone"),
        (#"{"bot": "gone"}"#, "gone"), (#""forge""#, "Pixelbots"),
    ])
    func whoeverElseWroteItIsSaid(_ by: String, _ name: String) async throws {
        for tainted in name == "Pixelbots" ? [false] : [false, true] {
            let stage = try await stage(card(Self.asks, by: by, tainted: tainted))
            let heard = try await stage.heard()
            let who = try #require(heard.first { $0.label.hasPrefix(Self.before) })
            #expect(who.label == "\(Self.before)\(name)" + (tainted ? ". \(Self.warning)" : ""))
            let text = try #require(heard.first { $0.label == Self.asks })
            #expect(abs(text.frame.minY - who.frame.maxY - Space.m) < 1)
            let drawn = try stage.picture()
            #expect(drawn.has(.muted, in: who.frame))
            #expect(drawn.has(.bad, in: who.frame) == tainted)
        }
    }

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

    @Test(arguments: [
        "Written by you", "You, 10:44", "What the card asks for, written by you",
        "# What the card asks for, written by you", "---",
    ])
    func aTextThatBeginsLikeAHeadIsStillABots(_ first: String) async throws {
        let stage = try await stage(card("\(first)\n\n\(Self.asks)", by: Self.lead, tainted: true))
        let heard = try await stage.heard()
        let whos = heard.filter { $0.label.hasPrefix("\(Self.before)lead") }
        let who = try #require(whos.first)
        #expect(whos.count == 1 && who.role == "AXHeading" && who.level == 1)
        let heads = heard.filter { $0.role == "AXHeading" && $0.label.hasPrefix(Self.before) }
        #expect(heads.map(\.level) == (first.hasPrefix("# ") ? [1, 2] : [1]))
        let drawn = try stage.picture()
        #expect(drawn.has(.botSky, in: who.frame) && drawn.has(.bad, in: who.frame))
        let text = try #require(heard.first { $0.label == Self.asks })
        #expect(text.frame.minY >= who.frame.maxY + Space.m)
    }

    @Test(arguments: [nil, "", " \n\n "])
    func withoutATextThereIsNoGapAndNoLine(_ text: String?) async throws {
        let stage = try await stage(card(text, by: Self.lead))
        let heard = try await stage.heard()
        #expect(!heard.contains { $0.label.hasPrefix(Self.before) || $0.label == Self.asks })
        #expect(heard.contains { $0.label == "Print a receipt twice" })
        #expect(!heard.contains { $0.label == "Today" })
        #expect(try !stage.picture().has(.bad))
    }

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
        link.refuse(.cardShow, "try in a moment")
        demo.store.take(changed(2_001), isShown: true)
        try await until { demo.store[card: 99].problem != nil }
        try await expectLeads()
    }

    private nonisolated static let long = "It begins here."
        + String(repeating: "\n\nTwelve words that go on and on until the text is long.", count: 260)

    @Test(arguments: [you, lead], [Setting.dark, .light])
    func aLongRequestIsCutAndOpensItsWholePage(_ by: String, _ setting: Setting) async throws {
        #expect(Self.long.count > 12_000)
        let demo = try await Demo(link: card(Self.long, by: by, tainted: true))
        let whereAt = Whereabouts()
        let stage = try await stage(demo, setting, whereAt: whereAt)
        let opening = try await stage.heard()
        let start = try #require(opening.first { $0.label == "It begins here." })
        let section = try #require(opening.first { $0.label == "What was asked" })
        // The author and outside-content warning can wrap under the section.
        #expect(start.frame.minY >= section.frame.maxY)
        #expect(start.frame.maxY < setting.screen.height / 2)
        try await stage.scroll()
        let all = "Show all \(Self.long.count.formatted(.number.locale(Forges.english))) characters"
        let button = try #require(try await stage.heard().first { $0.label == all })
        #expect(button.role == "AXButton" && button.frame.height >= Space.tap)
        button.press()
        #expect(whereAt.open[.chats] == [.asked(card: 99)])
        try stage.picture().keep("card-request-long-\(by == Self.you ? "yours" : "bots")-\(setting.name)")
    }

    @Test(arguments: [you, lead], [Setting.dark, .light])
    func theWholeTextSaysWhoWroteIt(_ by: String, _ setting: Setting) async throws {
        let link = try card("\(Self.long)\n\nThe rest is on #86.", by: by, tainted: true)
        let demo = try await Demo(link: link)
        demo.store.show([.card(99), .boards])
        await demo.session.settled()
        let place = Place.asked(card: 99)
        let whereabouts = Whereabouts()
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
        #expect(top.isOnly(.canvas, in: under(text.frame), setting.scheme))
        #expect(top.has(.bad, setting.scheme) == !isYours)
        #expect(top.has(.botSky, setting.scheme) == !isYours)
        if !isYours { #expect(abs(text.frame.minY - who.frame.maxY - Space.m) < 1) }
        try await stage.scroll()
        let end = try stage.picture()
        try end.keep("\(name)-end-\(setting.name)")
        end.expectBehindBar(setting, name)
        #expect(end.has(.markLink, setting.scheme))
        #expect(!(try await stage.heard().contains { $0.label.hasPrefix(Self.before) }))
        #expect(barTitle(place, factory: "acme") == "#99")
    }

    @Test func whatsSaidWaitsForTheCardsText() async throws {
        let text = String(repeating: "## A part\n\nWhat it asks for, in some words.\n\n", count: 250)
        let link = StagedLink(answers: [
            .cardShow: try shown(text, by: Self.lead, tainted: false, runs: true),
            .channelHistory: "[\(message(1, by: "backend-developer", "It prints twice now."))]",
            .approvalList: "[]", .runList: "[]",
        ], held: [.cardShow], isWriting: false)
        let demo = try await Demo(link: link)
        let stage = try await stage(demo)
        try await until { link.calls.contains(.channelHistory) }
        #expect(try await !stage.heard().contains { $0.label.contains("It prints twice now.") })
        link.release(.cardShow)
        try await until { demo.store[card: 99].value != nil }
        // The latest update is above the request, even when the latter
        // arrived late and fills many screens.
        let heard = try await stage.heard()
        let said = try #require(heard.first { $0.label == "It prints twice now." }, "\(heard.map { ($0.label, $0.frame) })")
        #expect(said.frame.minY > Stage.bar && said.frame.maxY < 760, "\(said.frame)")
        let section = try #require(heard.first { $0.label == "What was asked" })
        #expect(said.frame.maxY < section.frame.minY)
        #expect(said.frame.minX == Phone.pageInset + Space.l)
    }

    private func under(_ frame: CGRect) -> CGRect {
        CGRect(x: frame.minX, y: frame.maxY, width: frame.width, height: Space.s)
    }

    private func changed(_ seq: Int) -> EventRecord {
        EventRecord(seq: seq, factory: "acme", kind: "card.changed", subject: "card:99")
    }

    private func json(_ text: String) throws -> String {
        try String(decoding: JSONEncoder().encode(text), as: UTF8.self)
    }

    private func message(_ seq: Int, by author: String, _ text: String) -> String {
        """
        {"seq": \(seq), "id": "m\(seq)", "channel": "#99", "ts_ms": 1798109000000,
         "author": "\(author)", "author_kind": "\(author == "you" ? "you" : "bot")", "text": "\(text)"}
        """
    }

    private func shown(_ text: String?, by: String, tainted: Bool?, runs: Bool = false) throws -> String {
        let run = #""run": {"number": 151, "bot": "backend-developer", "status": "completed"},"#
        return """
            {"card": {"number": 99, "column": "backlog", "title": "Print a receipt twice",
                      "project": "shop", "priority": "normal", \(runs ? run : "")
                      "description": \(try text.map(json) ?? "null"),
                      "created_at_ms": 1798100000000, "updated_at_ms": 1798109000000},
             \(tainted.map { "\"tainted\": \($0)," } ?? "") "description_by": \(by)}
            """
    }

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
        _ demo: Demo, _ setting: Setting = .dark, _ number: Int = 99,
        whereAt: Whereabouts = Whereabouts()
    ) async throws -> Stage {
        try await Stage(
            PushedScreen(session: demo.session, place: .card(number), tab: .chats),
            of: demo.session, setting, whereAt, at: .card(number))
    }
}

extension Drawn {
    fileprivate func has(_ paint: Paint) -> Bool { has(paint, .dark) }
}
