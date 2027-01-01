import ForgeText
import ForgeWire
import SwiftUI
import Testing
@testable import ForgeStore
@testable import ForgeUI

@MainActor @Suite(.serialized) struct NoticeJourneyTests {
    @Test(arguments: [Talk.lead, .project("shop"), .card(83)], [false, true])
    func seenAndDismissRemoveTheNoticeAcrossBothAppsAndAllHistories(_ talk: Talk, _ desk: Bool) async throws {
        for deny in [false, true] {
            let link = NoticeJourneyLink(channel: talk.source)
            let demo = try await Demo(link: link)
            let stage = try await Stage(
                ChatScreen(session: demo.session, store: demo.store, talk: talk)
                    .environment(\.isDesk, desk).environment(\.device, desk ? .here : .phone),
                of: demo.session, desk ? Setting(name: "mac", screen: CGSize(width: 1180, height: 900), foot: 0, head: 0) : .dark)
            let before = try await stage.heard()
            #expect(before.contains { $0.label.contains("developer mentioned you") })
            let ask = try #require(demo.store.asks.value?.first)
            if desk { #expect(await demo.store.answer(ask.id, deny ? .deny : .once) == nil) }
            else { await demo.store.answers.give(deny ? .deny : .once, to: ask, in: demo.store) }
            await demo.session.settled()
            try await stage.settle()
            func check() async throws {
                let heard = try await stage.heard()
                #expect(!heard.contains { $0.label.contains("developer mentioned you") })
                #expect(heard.contains { $0.label.contains("Original words:") })
                #expect(demo.store.chat(talk).messages.map(\.id) == ["original", "notice"], "remove display only, never the bot's words or stored notice")
            }
            try await check()
            await demo.store.loadChat(talk)
            try await check()
            link.close()
            try await until { !demo.store.isConnected }
            link.connect()
            try await until { demo.store.isConnected }
            await demo.session.settled()
            try await check()
            if talk == .lead {
                try stage.picture().keep("349-mention-\(desk ? "mac" : "phone")-\(deny ? "dismiss" : "seen")")
            }
        }
    }
}
