import ForgeText
import ForgeWire
import Foundation
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

@MainActor @Suite(.serialized) struct ChatResultScreens {
    private let window = Setting(name: "dark", screen: CGSize(width: 1_440, height: 900), foot: 0, head: 0)

    @Test(arguments: [ColorScheme.dark, .light])
    func hoveringAResultChangesOnlyTheInside(_ scheme: ColorScheme) async throws {
        let demo = try await Demo()
        demo.store.show([.results])
        await demo.store.settled()
        var result = try #require(demo.store.shelf.results.value?.first)
        result.pictures = []
        let setting = Setting(name: "result", scheme: scheme, screen: CGSize(width: 420, height: 480), foot: 0, head: 0)
        var first: CGRect?
        var fills = Set<UInt32>()
        for state in ["rest", "hover", "press"] {
            let stage = try await Stage(
                ChatResultBubble(store: demo.store, result: result)
                    .environment(\.isDesk, true)
                    .environment(\.isAllPointedAt, state == "hover")
                    .environment(\.isPressed, state == "press"),
                of: demo.session, setting)
            let button = try #require(try await stage.heard().first { $0.role == "AXButton" && $0.label.contains("See details") })
            let frame = button.frame
            if let first { #expect(frame == first) } else { first = frame }
            #expect(frame.width == Fixed.resultBubble)
            let picture = try stage.picture()
            try picture.keep("result-\(scheme)-\(state)")
            let outside = CGRect(x: frame.minX - 5, y: frame.midY, width: 4, height: 3)
            #expect(picture.isOnly(.canvas, in: outside, scheme))
            let inside = CGRect(x: frame.minX + 6, y: frame.midY, width: 1, height: 1)
            fills.insert(try #require(picture.pixels(inside).first))
        }
        #expect(fills.count == 3)
    }

    @Test func yourMessagesUseThePhoneBubbleOnTheMacToo() async throws {
        let demo = try await Demo()
        let reading = Reading("How does it look?")
        for desk in [false, true] {
            let stage = try await Stage(
                Bubble(reading: reading, parts: reading.parts.indices, bots: []) {}
                    .environment(\.isDesk, desk), of: demo.session)
            let picture = try stage.picture()
            try picture.keep(desk ? "bubble-mac" : "bubble-phone")
            // The Mac has smaller type. Check the shared bubble fill in
            // the trailing padding, clear of both the text and the corner.
            let bubble = try #require(try await stage.heard().first { $0.label.contains(reading.text) })
            let fill = CGRect(x: bubble.frame.maxX - Space.s, y: bubble.frame.midY, width: 2, height: 2)
            #expect(picture.isOnly(.raised, in: fill))
        }
    }

    @Test func namesKeepCardNumbersAndOnlyCataloguedInternalLinks() throws {
        let markup = Markup("shop #83 @backend-developer `shop` https://shop.test")
        let names = MessageNames(projects: ["shop"], cards: [83: "Refunds"], bots: ["backend-developer"])
        let ink = Ink(markup: markup, cards: [], measures: Measures(.large), scheme: .dark, names: names)
        let line = try #require(markup.blocks.first.flatMap { if case .line(let line) = $0 { line } else { nil } })
        let words = ink.words(of: line)
        #expect(ink.spoken(words).hasPrefix("shop #83 · Refunds @backend-developer shop"))
        let links = words.runs[\.link].compactMap { $0.0 }.filter(MessageDestination.isInternal)
        #expect(links == [MessageDestination.project("shop").url, MessageDestination.card(83).url,
                          MessageDestination.bot("backend-developer").url])
        #expect(words.addresses.map(\.absoluteString) == ["https://shop.test"])
    }

    @Test func linksStayInTheCurrentTabAndPreserveTheOtherTabsAndDraft() async throws {
        let demo = try await Demo()
        let at = Whereabouts()
        at.tap(.projects)
        at.push(.project("shop"))
        at.tap(.chats)
        demo.store.chat(.lead).draft = "Keep my words"
        for destination in [MessageDestination.project("shop"), .card(83), .bot("backend-developer")] {
            at.follow(destination)
            #expect(at.tab == .chats)
            if case .card(let number) = destination {
                #expect(at.open[.chats]?.last == .originalCard(number))
            }
            at.open[.chats]?.removeLast()
            #expect(at.open[.projects] == [.project("shop")])
            #expect(demo.store.chat(.lead).draft == "Keep my words")
        }
        #expect(demo.store.messageNames(includingFiles: false).destination(for: MessageDestination.file(project: "shop", name: "refunds-explained.md").url) == nil)
    }

    @Test(arguments: [false, true])
    func chatResultSeparatesTheCardFromItsOutcome(_ desk: Bool) async throws {
        let demo = try await Demo(link: FinishedDeskLink())
        demo.store.show([.results])
        await demo.store.settled()
        let result = try #require(demo.store.shelf.result(ofCard: 80))
        let at = Whereabouts()
        let stage = try await Stage(
            ChatResultBubble(store: demo.store, result: result).environment(\.isDesk, desk),
            of: demo.session, desk ? window : .dark, at)
        let heard = try await stage.heard()
        let card = try #require(heard.first { $0.role == "AXButton" && $0.label == "Open card #80" })
        let outcome = try #require(heard.first { $0.role == "AXButton" && $0.label.contains("See details") })
        if !desk {
            // The tap target uses the left inset instead of widening the gap after the number.
            #expect(abs(card.frame.minX - outcome.frame.minX) < 1)
            #expect(card.frame.width >= Space.tap && card.frame.height >= Space.tap)
        }
        card.press()
        #expect(at.open[.chats] == [.originalCard(80)])
        at.open[.chats] = []
        outcome.press()
        #expect(at.open[.chats] == [.card(80)])
    }

    @Test func aResultOpensTheWorkAndBackKeepsTheChatAndDraft() async throws {
        let demo = try await Demo(link: ChatResultsLink())
        let stage = try await Stage(DeskView(session: demo.session, opening: "chat"), of: demo.session, window)
        try await until { demo.store.shelf.results.value != nil && demo.store.referenceCards.contains { $0.number == 80 } }
        await demo.session.settled()
        demo.store.chat(.lead).draft = "Keep these words"
        try await stage.settle()
        let before = try await stage.heard()
        let result = try #require(before.first { $0.role == "AXButton" && $0.label.contains("You can now refund single things") })
        let position = result.frame
        result.press()
        try await until { demo.store[card: 80].value != nil }
        try await stage.settle()
        let work = try await stage.heard()
        let prompts = work.filter { $0.role == "AXTextField" }
        #expect(prompts.map(\.label) == ["Write about this"])
        #expect(prompts.allSatisfy { ($0.value ?? "").isEmpty })
        #expect(demo.store.chat(.lead).draft == "Keep these words")
        #expect(work.contains { $0.role == "AXButton" && $0.label == "shop" && $0.isSelected })
        #expect(work.contains { $0.role == "AXButton" && $0.label == "lead" })
        try stage.press(33, .command, "[")
        try await stage.settle()
        let returned = try #require(try await stage.heard().first { $0.role == "AXButton" && $0.label.contains("You can now refund single things") })
        #expect(abs(returned.frame.minY - position.minY) < 1)
        #expect(demo.store.chat(.lead).draft == "Keep these words")
        returned.press()
        try await stage.settle()
        try stage.press(53, [], "\u{1B}")
        try await stage.settle()
        #expect(try await stage.heard().contains { $0.role == "AXTextField" })
    }

    /// One dark/light round of the four requested places. These are hosted
    /// SwiftUI screens, not Simulator captures or a phone installation.
    @Test func drawTheChatsAndEachProjectsAll() async throws {
        let schemes: [ColorScheme] = ProcessInfo.processInfo.environment["FORGE_RESULT_REDRAW"] == "dark" ? [.dark] : [.dark, .light]
        for scheme in schemes {
            let name = scheme == .dark ? "dark" : "light"
            do {
                let demo = try await Demo(link: ChatResultsLink())
                let stage = try await Stage(DeskView(session: demo.session, opening: "chat"), of: demo.session, window.with { $0.scheme = scheme })
                try await until { demo.store.shelf.results.value != nil && demo.store.referenceCards.contains { $0.number == 80 } }
                await demo.session.settled()
                try await stage.settle()
                try stage.picture().keep("mac-chat-\(name)")
            }
            do {
                let demo = try await Demo(link: ChatResultsLink())
                let stage = try await Stage(DeskView(session: demo.session, opening: "done:shop"), of: demo.session, window.with { $0.scheme = scheme })
                try await until { demo.store.shelf[results: "shop", before: nil].value != nil }
                await demo.session.settled()
                try await stage.settle()
                try stage.picture().keep("mac-all-\(name)")
            }
            let phone = Setting(name: name, scheme: scheme)
            do {
                let demo = try await Demo(link: ChatResultsLink())
                let stage = try await Stage(ChatScreen(session: demo.session, store: demo.store, talk: .lead), of: demo.session, phone)
                await demo.session.settled()
                try await stage.settle()
                try stage.picture().keep("iphone-chat-\(name)")
            }
            do {
                let demo = try await Demo(link: ChatResultsLink())
                let stage = try await Stage(ResultsScreen(session: demo.session, store: demo.store, project: "shop", tab: .projects), of: demo.session, phone, at: .projectResults("shop"))
                await demo.session.settled()
                try await stage.settle()
                try stage.picture().keep("iphone-all-\(name)")
            }
        }
    }
}
