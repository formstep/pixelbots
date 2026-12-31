import ForgeDemo
import ForgeText
import ForgeWire
import Foundation
import Testing

@testable import ForgeLink
@testable import ForgeStore

/// ADR 71: a project that's deleted, here or elsewhere, leaves nothing of it
/// to show.
@MainActor
@Suite(.timeLimit(.minutes(1))) struct DeletingTests {
    private func mac() async -> FactoryStore {
        let store = FactoryStore(id: "acme", link: DemoLink(), clock: .demo())
        store.show([.projects, .boards])
        await store.settled()
        return store
    }

    @Test func whatGoesIsSaidBeforeItGoes() async throws {
        let store = await mac()
        let deleting = Deleting()
        await deleting.ask("csv import", in: store)
        guard case .goes(let what) = deleting.asked else { Issue.record("\(deleting.asked as Any)"); return }
        #expect(what.name == "csv import")
        #expect(store.project("csv import") != nil)
        deleting.asked = nil
        await deleting.delete(what)
        await store.settled()
        #expect(deleting.asked == nil)
        #expect(store.project("csv import") == nil && store.project("shop") != nil)
        // Said yes to twice, it says why there's nothing to delete.
        await deleting.delete(what)
        #expect(deleting.asked == .failed("there's no project `csv import`"))
    }

    @Test func aRefusalNamesNoCommand() async throws {
        let store = await mac()
        let deleting = Deleting()
        await deleting.ask("shop", in: store)
        let main = Deletion.refused(
            project: "shop", why: "It's the main project, which takes the work that names no other.")
        #expect(deleting.asked == main)
        // The dialog that's open stays what it is.
        await deleting.ask("csv import", in: store)
        #expect(deleting.asked == main)
    }

    /// A phone, or a Mac that's paired like one, has no way to ask.
    @Test func overAPhonesLinkNothingIsAsked() async {
        let link = FakeLink()
        let store = FactoryStore(id: "acme", link: link, clock: .demo())
        #expect(await store.deletion(of: "shop") == .refused(project: "shop", why: Unanswered.noWay.said))
        #expect(await store.delete(project: "shop") != nil)
        #expect(link.asked() == [])
    }

    /// `project.list` or `board.list` without checkout.
    private func without(_ method: ForgeWire.Method, _ key: String) async throws -> String {
        let data = try await DemoLink().call(method, Wire.encode(FactoryParams(factory: "acme")))
        let all = try #require(JSONSerialization.jsonObject(with: data) as? [[String: Any]])
        let left = all.filter { $0[key] as? String != "checkout" }
        #expect(left.count == all.count - 1)
        return String(decoding: try JSONSerialization.data(withJSONObject: left), as: UTF8.self)
    }

    /// The iPhone has its page, its chat and one of its cards open.
    @Test func aPhoneKeepsNothingOfAProjectThatWasDeleted() async throws {
        let world = try await World.open()
        let store = try world.acme
        let needs: Set<Need> = [
            .projects, .boards, .board(project: "checkout"), .newest(in: "checkout"), .chat(.project("checkout")),
            .card(40), .chat(.card(40)), .board(project: "shop"), .chat(.project("shop")), .card(83),
        ]
        store.show(needs)
        await store.settled()
        #expect(store[card: 40].value?.card.project == "checkout")
        let shops = store.chat(.project("shop")).messages.count
        store.chat(.project("checkout")).draft = "for nobody"

        world.link.answer(.projectList, try await without(.projectList, "name"))
        world.link.answer(.boardList, try await without(.boardList, "project"))
        world.link.fail(.cardShow, .refused(RpcError(code: 4, message: "there's no card #40")))
        try await world.happen("project.deleted", "factory")

        #expect(store.project("checkout") == nil)
        #expect(store.boards.value?.contains { $0.project == "checkout" } == false)
        #expect(store[card: 40].value == nil && store[card: 40].problem == "there's no card #40")
        #expect(store.chat(.project("checkout")).draft.isEmpty)
        #expect(!store.hasNews(in: "checkout"))
        // What's another's stays.
        #expect(store[board: "shop"].value != nil && store[card: 83].value != nil)
        #expect(store.chat(.project("shop")).messages.count == shops && shops > 0)
    }

    /// Deleted while the phone was away: no event says so any more.
    @Test func itsGoneAfterATimeAwayToo() async throws {
        let world = try await World.open()
        let store = try world.acme
        store.show([.projects, .board(project: "checkout")])
        await store.settled()
        world.link.lose(.macAway)
        try await world.until { !world.session.isOpen }
        world.link.answer(.projectList, try await without(.projectList, "name"))
        world.link.fail(.boardShow, .refused(RpcError(code: 4, message: "there's no project checkout")))
        try await world.connect()
        #expect(store.project("checkout") == nil && store[board: "checkout"].value == nil)
    }
}
