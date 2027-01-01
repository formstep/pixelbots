import ForgeLink
import ForgeText
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI
@testable import ForgeWire

@MainActor @Suite(.serialized) struct PhoneOutbox {
    @Test(arguments: [Talk.card(84), .project("shop")], [Setting.dark, .light])
    func retainedMessagesWaitInChatWithoutChangingTheirDestination(_ talk: Talk, _ setting: Setting) async throws {
        let link = StagedLink(answers: [.channelHistory: "[]", .approvalList: "[]", .runList: "[]"], isWriting: false, writesOnce: true)
        let demo = try await Demo(link: link)
        let store = demo.store
        let refusal = "Not now: keep these words."
        link.refuse(.channelPost, refusal)
        #expect(await store.send("A refused message", to: talk) == .refused(refusal))
        link.lose(.macAway)
        try await until { !store.isConnected }
        #expect(await store.send("A held message", to: talk) == .held)
        let chat = store.chat(talk)
        let retained = chat.outgoing
        let whereAt = Whereabouts()
        whereAt.tap(.projects)
        let work = try await Stage(
            PhoneWork(session: demo.session, store: store, number: 84, tab: .projects),
            of: demo.session, setting, whereAt, at: .card(84))
        link.connect()
        try await until { store.isConnected }
        await demo.session.settled()
        try await work.settle()
        #expect(try link.posts.count == 1, "reading work must never resume hidden messages")
        #expect(chat.outgoing == retained)

        store.chat(.lead).draft = "Keep my new draft"
        whereAt.tap(.chats)
        let stage = try await Stage(
            FirstScreen(session: demo.session, tab: .chats), of: demo.session,
            setting, whereAt)
        link.lose(.macAway)
        try await until { !store.isConnected }
        link.connect()
        try await until { store.isConnected }
        await demo.session.settled()
        try await stage.settle()
        #expect(try link.posts.count == 1, "exposing retained outboxes in Chat still sends nothing by itself")
        #expect(chat.outgoing == retained)
        let heard = try await stage.heard()
        let destination = talk == .card(84) ? "To card #84" : "To project shop"
        #expect(heard.contains { $0.label == destination })
        #expect(!heard.contains { $0.label.contains("Say what you want, and it proposes") }, "a retained outbox is not an empty new chat")
        #expect(heard.contains { $0.label == refusal })
        #expect(heard.contains { $0.label == "Not sent yet" })
        let prompt = try #require(heard.first { $0.role == "AXTextField" })
        let sends = heard.filter { ["Send", "Send again"].contains($0.label) && $0.role == "AXButton" && $0.frame.maxY < prompt.frame.minY }
        try #require(sends.count == 2)
        #expect(sends.map(\.label) == ["Send again", "Send"], "retention is not an attempt")
        #expect(heard.count { $0.label == "Delete" && $0.role == "AXButton" } == 2)
        try stage.picture().keep("phone-retained-\(talk == .card(84) ? "card" : "project")-\(setting.name)")
        for (index, send) in sends.enumerated() {
            send.press()
            try await until { try link.posts.count == index + 2 }
            let post = try #require(link.posts.last)
            #expect(post.channel == talk.source)
            #expect(post.requestId == retained[index].request.uuidString.lowercased())
            #expect(post.text == retained[index].text)
        }
        await demo.session.settled()
        try await stage.settle()
        for delete in try await stage.heard() where delete.label == "Delete" && delete.role == "AXButton" {
            delete.press()
        }
        #expect(chat.outgoing.isEmpty)
        #expect(store.chat(.lead).draft == "Keep my new draft")
        #expect(store.chat(.lead).outgoing.isEmpty)
        #expect(try link.posts.count == 3)
    }
}
