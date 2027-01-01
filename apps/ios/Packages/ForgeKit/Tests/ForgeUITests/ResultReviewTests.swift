import ForgeDemo
import ForgeText
import ForgeWire
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

@MainActor @Suite(.serialized) struct ResultReviewTests {
    private let window = Setting(name: "window", screen: CGSize(width: 1_440, height: 900), foot: 0, head: 0)

    @Test(arguments: [false, true], [false, true])
    func outsideWarningsPrecedeTheWordsAndPicturesOnBothApps(_ isDesk: Bool, _ hasPicture: Bool) async throws {
        let demo = try await Demo()
        demo.store.show([.results])
        await demo.store.settled()
        var result = try #require(demo.store.shelf.results.value?.first)
        if !hasPicture { result.pictures = [] }
        var heights: [CGFloat] = []
        for tainted in [false, true] {
            result.tainted = tainted
            let stage = try await Stage(
                ChatResultBubble(store: demo.store, result: result).environment(\.isDesk, isDesk),
                of: demo.session, isDesk ? window : .dark)
            let button = try #require(try await stage.heard().first { $0.role == "AXButton" && $0.label.contains(result.words) })
            #expect(button.label.hasPrefix(PhoneResultWarning.words) == tainted)
            #expect(button.label.hasSuffix("See details"))
            #expect(button.label.contains("\(result.project), card \(result.card), \(result.title). \(result.words)"))
            #expect(try await stage.heard().count { $0.role == "AXButton" && $0.label.contains("See details") } == 1)
            if !tainted && !isDesk {
                try stage.picture().keep(hasPicture ? "result-button-picture" : "result-button-text")
            }
            heights.append(button.frame.height)
        }
        #expect(heights[1] > heights[0] + Space.l, "the warning is drawn, not only spoken")
    }

    /// On every page of the Mac: you know it before you read what it says.
    @Test(arguments: ["done:shop", "card:80"], [false, true])
    func outsideWarningsStandAboveAResultsWords(_ place: String, _ isOutside: Bool) async throws {
        let demo = try await Demo(link: OutsideResultsLink(isOutside: isOutside))
        let stage = try await Stage(DeskView(session: demo.session, opening: place), of: demo.session, window)
        await demo.store.settled()
        try await stage.settle()
        try expectWarning(isOutside, in: try await stage.heard())
    }

    @Test(arguments: [false, true])
    func aQuestionsResultWarnsBeforeItsWords(_ isOutside: Bool) async throws {
        let demo = try await Demo(link: OutsideResultsLink(isOutside: isOutside))
        demo.store.show([.results])
        await demo.store.settled()
        let done = try Wire.decode(Ask.Done.self, from: Data(#"{"card": 80, "title": "Refund a part of an order", "starts": []}"#.utf8))
        let stage = try await Stage(DeskAskedResult(store: demo.store, done: done, run: nil), of: demo.session, window)
        try expectWarning(isOutside, in: try await stage.heard())
    }

    private func expectWarning(_ isOutside: Bool, in heard: [Stage.Heard]) throws {
        let words = try #require(heard.first { $0.label.contains("You can now refund single things") })
        let warning = heard.first { $0.label.contains("Check it before you rely on it") }
        #expect((warning != nil) == isOutside)
        if let warning { #expect(warning.frame.maxY <= words.frame.minY) }
    }

    @Test(arguments: [false, true])
    func aProjectsDoneSaysFromOutsideFirst(_ isOutside: Bool) async throws {
        let demo = try await Demo(link: OutsideResultsLink(isOutside: isOutside))
        let stage = try await Stage(DeskView(session: demo.session, opening: "project:shop"), of: demo.session, window)
        await demo.store.settled()
        try await stage.settle()
        let result = try #require(try await stage.heard().first {
            $0.role == "AXButton" && $0.label.contains("You can now refund single things")
        })
        #expect(result.label.hasPrefix("from outside, ") == isOutside)
    }

    /// The list of a project has accepted work alone, and its count with it;
    /// the one of the whole factory also has what waits for your yes.
    @Test func workThatWaitsForYourYesIsNotInDoneOrItsCount() async throws {
        let demo = try await Demo()
        let stage = try await Stage(DeskView(session: demo.session, opening: "project:shop"), of: demo.session, window)
        demo.store.show([.results])
        await demo.store.settled()
        try await stage.settle()
        #expect(demo.store.shelf.results.value?.contains { $0.card == 80 } == true)
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label == "Done, all 1" })
        #expect(!heard.contains { $0.label.contains("You can now refund single things") })
    }

    @Test(arguments: [true, false])
    func aRealMacDoneAnswerReplacesOnlyItsYesReceipt(_ yes: Bool) async throws {
        let link = ResultAnswerLink()
        let demo = try await Demo(link: link)
        let at = Whereabouts()
        let stage = try await Stage(
            ChatScreen(session: demo.session, store: demo.store, talk: .lead)
                .environment(\.isDesk, true).environment(\.device, .here),
            of: demo.session, window, at)
        try await Task.sleep(for: Desk.rest * 2)
        try await stage.scroll(listAt: 1)
        try await stage.settle()
        if !yes {
            try await stage.write()
            try #require(stage.draftEditor).insertText("Still missing something", replacementRange: NSRange(location: NSNotFound, length: 0))
            try await stage.settle()
        }
        let name = yes ? "Yes, it's done" : "Send"
        let button = try #require(try await stage.heard().first { $0.role == "AXButton" && $0.label == name })
        #expect(button.isOn)
        button.press()
        let queue = at.questions(in: demo.store)
        try await until { queue.receipts.count == 1 }
        #expect(link.answers.count == 1)
        #expect(queue.receipts.first?.doneCard == (yes ? 80 : nil))
        demo.store.retry([.board(project: "shop"), .results])
        await demo.store.settled()
        try await stage.settle()
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label.hasPrefix("You answered") } == !yes)
        #expect(heard.contains { $0.role == "AXButton" && $0.label.contains("You can now refund single things") } == yes)
    }

    @Test(arguments: [false, true])
    func workOlderThanTheNewest200OpensWithItsSentencePicturesAndChecks(_ isDesk: Bool) async throws {
        let demo = try await Demo(link: OlderResultLink())
        demo.store.show([.results, .projectResults("shop", before: OlderResultLink.cursor)])
        await demo.store.settled()
        #expect(demo.store.shelf.results.value?.count == 200)
        #expect(demo.store.shelf.results.value?.contains { $0.card == 80 } == false)
        let at = Whereabouts()
        let page = Place.card(80)
        at.push(page)
        let stage = try await Stage(
            Group {
                if isDesk {
                    DeskView(session: demo.session, opening: "card:80")
                } else {
                    PushedScreen(session: demo.session, place: page, tab: .chats)
                }
            },
            of: demo.session, isDesk ? window : .dark, at, at: page)
        await demo.store.settled()
        try await stage.settle()
        var heard = try await stage.heard()
        #expect(heard.contains { $0.label.contains("You can now refund single things") })
        if isDesk {
            #expect(heard.contains { $0.label == "After" })
        } else {
            #expect(heard.contains { $0.label.contains("After") })
            try await stage.scroll()
            heard = try await stage.heard()
        }
        #expect(heard.contains { $0.label.contains("Refunded one bowl of three things") })
    }
}
