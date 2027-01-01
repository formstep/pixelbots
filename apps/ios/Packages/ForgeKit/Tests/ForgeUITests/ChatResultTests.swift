import ForgeText
import ForgeWire
import Foundation
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

@MainActor @Suite(.serialized) struct ChatResultScreens {
    private let window = Setting(name: "dark", screen: CGSize(width: 1_440, height: 900), foot: 0, head: 0)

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
        let empty = MessageMarks(names: names, looks: Looks([]), measures: Measures(.large), face: .body, scheme: .dark)
        #expect(empty.icon(for: MessageDestination.card(83).url) != nil)
        #expect(empty.icon(for: MessageDestination.card(84).url) == nil)
        #expect(empty.icon(for: MessageDestination.bot("backend-developer").url) == nil)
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
            at.open[.chats]?.removeLast()
            #expect(at.open[.projects] == [.project("shop")])
            #expect(demo.store.chat(.lead).draft == "Keep my words")
        }
        #expect(demo.store.messageNames(includingFiles: false).destination(for: MessageDestination.file(project: "shop", name: "refunds-explained.md").url) == nil)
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
