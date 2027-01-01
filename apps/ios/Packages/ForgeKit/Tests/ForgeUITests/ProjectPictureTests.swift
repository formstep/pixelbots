import SwiftUI
import Testing

@testable import ForgeLink
@testable import ForgeStore
@testable import ForgeUI

/// Quiet projects and disappearing destinations. Now/Done/Next and Talk
/// are covered by PhoneWorkTests/PhoneResults; project chats are gone.
extension Pictures {
    @Test func theQuietProjectsAreAPageOfTheirOwn() async throws {
        let session = try await Demo().session
        for setting in [Setting.dark, .light] {
            let stage = try await Stage(
                PushedScreen(session: session, place: .quiet, tab: .projects), of: session, setting,
                at(.projects), at: .quiet)
            let heard = try await stage.heard()
            let rows = heard.filter { $0.role == "AXButton" && $0.frame.minX == Phone.pageInset }
            #expect(rows.first?.label == "csv import, Shops bring their orders from another system, Friday")
            #expect(rows.count == 4 && Set(rows.map(\.frame.height)).count == 1)
            try stage.picture().keep("projects-quiet-\(setting.name)")
        }
    }

    @Test func thePageOfQuietProjectsSaysWhenNoneIs() async throws {
        let session = try await Demo(factory: "notes-app").session
        for setting in [Setting.dark, .light] {
            let stage = try await Stage(
                PushedScreen(session: session, place: .quiet, tab: .projects), of: session, setting,
                at(.projects), at: .quiet)
            #expect(try await stage.heard().first?.label == "No project is quiet now.")
        }
    }

    @Test func aProjectThatsGoneSaysSo() async throws {
        let demo = try await Demo()
        for setting in [Setting.dark, .light] {
            let stage = try await stage(.project("refunds"), demo.session, setting)
            let heard = try await stage.heard()
            #expect(heard.first?.label == "refunds isn't there any more.")
            #expect(!heard.contains { $0.label == "Try again" || $0.role == "AXTextField" })
        }
    }

    @Test(arguments: [
        (Place.project("mobile till"), "mobile till isn't there any more."),
        (.card(44), "This work isn't here any more."),
        (.projectResults("mobile till"), "mobile till isn't there any more."),
    ])
    func aDeletedDestinationCannotWriteAndKeepsTheChatDraft(place: Place, words: String) async throws {
        let demo = try await Demo()
        demo.store.chat(.lead).draft = "Keep what I wrote"
        let whereAt = at(.projects)
        whereAt.push(place)
        let stage: Stage
        if case .projectResults(let project) = place {
            // PushedScreen on this test host would open the Mac's results.
            stage = try await Stage(
                ResultsScreen(session: demo.session, store: demo.store, project: project, tab: .projects),
                of: demo.session, .dark, whereAt, at: place)
        } else {
            stage = try await Stage(
                PushedScreen(session: demo.session, place: place, tab: .projects),
                of: demo.session, .dark, whereAt, at: place)
        }
        let before = try await stage.heard()
        #expect(!before.contains { $0.label == words })
        #expect(before.contains { $0.role == "AXTextField" })
        #expect(await demo.store.delete(.project("mobile till")) == nil)
        try await until { demo.store.project("mobile till") == nil }
        await demo.session.settled()
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label == words }, "\(heard.map(\.label))")
        #expect(!heard.contains { $0.label == "Try again" || $0.label == "Send" || $0.role == "AXTextField" })
        #expect(demo.store.chat(.lead).draft == "Keep what I wrote")
        #expect(demo.store.chat(.lead).outgoing.isEmpty)
        #expect(whereAt.open[.projects] == [place])
    }

    @Test func aCardsLongTextStaysToReadWithoutAPromptOnceTheCardIsGone() async throws {
        let demo = try await Demo()
        let place = Place.asked(card: 44)
        let text = LongText(words: "What the card asked for", from: .message(isYours: false))
        let stage = try await Stage(
            MessageScreen(session: demo.session, store: demo.store, tab: .projects, talk: .card(44), text: text),
            of: demo.session, .dark, at(.projects), at: place)
        #expect(try await stage.heard().contains { $0.role == "AXTextField" })
        #expect(await demo.store.delete(.project("mobile till")) == nil)
        try await until { demo.store.project("mobile till") == nil }
        await demo.session.settled()
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label.contains("What the card asked for") }, "\(heard.map(\.label))")
        #expect(!heard.contains { $0.role == "AXTextField" || $0.label == "Send" })
    }
}
