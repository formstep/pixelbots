import AppKit
import ForgeDemo
import ForgeWire
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

@MainActor @Suite(.serialized) struct RequestTrailTests {
    private func window(_ width: CGFloat, _ scheme: ColorScheme = .dark) -> Setting {
        Setting(name: "mac-\(Int(width))-\(scheme)", scheme: scheme,
                screen: CGSize(width: width, height: 900), foot: 0, head: 0)
    }

    @Test func eachBotOpensItsOwnMemoryAndPermissions() async throws {
        let center = NotificationCenter.default
        let observer = center.addObserver(forName: NSMenu.didBeginTrackingNotification, object: nil, queue: nil) { _ in
            Issue.record("The offscreen test started tracking a native menu.")
        }
        defer { center.removeObserver(observer) }

        let demo = try await Demo(link: RequestTrailLink())
        let bots = demo.store.team.map(\.id)
        #expect(bots.count == 6)
        for bot in bots {
            for name in ["Memory", "About & permissions"] {
                let navigation = Whereabouts()
                let session = Session(link: RequestTrailLink(), clock: .demo())
                let desk = DeskView(session: session, opening: "chat", whereabouts: navigation)
                let stage = try await Stage(desk, of: session, window(1180))
                try await until { session.shown?.bots.value != nil }
                let store = try #require(session.shown)
                store.chat(.lead).draft = "Keep this draft"
                let sidebar = try await stage.heard()
                try #require(sidebar.first {
                    $0.role == "AXButton" && $0.frame.maxX <= Desk.sidebar.most &&
                        ($0.label == bot || $0.label.hasPrefix(bot + ","))
                }).press()
                let page = try await stage.heard()
                let more = try #require(page.first { $0.role == "AXMenuButton" && $0.frame.minX >= Desk.sidebar.ideal })
                let title = try #require(page.first { $0.role == "AXStaticText" && $0.label == bot })
                if bot == "tester", name == "Memory" { try stage.picture().keep("mac-bot-menu") }
                #expect(more.isOn)
                // A native popup tracks the user's keyboard even when its parent is offscreen.
                // Build the same menu items and dispatch the action without presenting it.
                let menu = NSHostingMenu(rootView: DeskBotMenu.actions(for: bot, in: navigation))
                menu.update()
                let items = menu.items.filter { !$0.isSeparatorItem }
                #expect(items.map(\.title) == ["Memory", "About & permissions"])
                #expect(items.allSatisfy { $0.image != nil })
                menu.performActionForItem(at: try #require(menu.items.firstIndex { $0.title == name }))
                if name == "Memory" {
                    try await until { store.shelf[memories: bot].value != nil }
                } else {
                    try await until { store.shelf[about: bot].value != nil }
                }
                let opened = try await stage.heard()
                #expect(opened.contains { $0.role == "AXHeading" && $0.label == name })
                let heading = try #require(opened.first { $0.role == "AXStaticText" && $0.label == bot })
                #expect(abs(heading.frame.minY - title.frame.minY) <= 1)
                if name == "Memory" {
                    #expect(opened.contains { $0.label.contains("learned on") || $0.label.contains("No saved notes") })
                }
                #expect(opened.contains { $0.isSelected && ($0.label == bot || $0.label.hasPrefix(bot + ",")) })
                if bot == "tester" { try stage.picture().keep(name == "Memory" ? "mac-memory" : "mac-about") }
                let back = try #require(opened.first {
                    $0.role == "AXButton" && $0.label == bot && $0.frame.minX >= Desk.sidebar.ideal && $0.frame.minY < Space.tap
                })
                back.press()
                #expect(try await stage.heard().contains { $0.role == "AXMenuButton" && $0.frame.minX >= Desk.sidebar.ideal })
                #expect(store.chat(.lead).draft == "Keep this draft")
            }
        }
    }

    @Test(arguments: [760.0, 1180.0], [ColorScheme.dark, .light])
    func settingsContainsSharedControlsOnly(_ width: Double, _ scheme: ColorScheme) async throws {
        let session = Session(link: RequestTrailLink(), clock: .demo())
        let stage = try await Stage(DeskView(session: session, opening: "settings"), of: session, window(width, scheme))
        try await until { session.shown?.shelf.settings.value != nil }
        let top = try await stage.heard()
        try await stage.scroll(widerThan: Desk.sidebar.most)
        let all = top + (try await stage.heard())
        for name in ["What bots may do", "Memory", "Usage", "Used today", "Without being asked", "Nightly e2e"] {
            #expect(!all.contains { $0.label == name })
        }
        for name in ["Working at once", "Services and keys", "Phones and other Macs"] {
            #expect(all.contains { $0.label.contains(name) }, "\(name)")
        }
        try stage.picture().keep("settings-scrolled-\(Int(width))-\(scheme)")
    }

    @Test(arguments: [83, 0, 99999])
    func interruptedWorkHasOneRealDestinationOrNone(_ card: Int) async throws {
        let demo = try await Demo(link: RequestTrailLink())
        var run = try #require(demo.store.runs.value?.first)
        run.card = card == 0 ? nil : card
        run.status = .known(.interrupted)
        run.standing = .known(.canGoOn)
        let at = Whereabouts()
        let stage = try await Stage(
            RunActions(store: demo.store, run: run, problem: .constant(nil)).environment(\.isDesk, true),
            of: demo.session, .dark, at)
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label == "Go on" })
        #expect(heard.contains { $0.label == "Give it up…" })
        #expect(!heard.contains { ["See what it did", "Open card"].contains($0.label) })
        let open = heard.filter { $0.role == "AXButton" && $0.label == "Open work" }
        #expect(open.count == (card == 83 ? 1 : 0))
        open.first?.press()
        #expect(at.open[.chats] == (card == 83 ? [.card(83)] : nil))
    }

    @Test(arguments: ["Description of the original request", "", "   ", "absent"], [false, true])
    func finishedWorkRetainsOnlyTheOriginalRequest(_ description: String, _ desk: Bool) async throws {
        let title = description == "absent" ? " " : "Original request, not the result headline"
        let link = RequestTrailLink(title: title, description: description == "absent" ? nil : description)
        let demo = try await Demo(link: link)
        let stage = try await Stage(
            Group {
                if desk { DeskPushed(session: demo.session, store: demo.store, place: .card(80)).environment(\.isDesk, true) }
                else { PhoneWork(session: demo.session, store: demo.store, number: 80, tab: .chats) }
            }, of: demo.session, desk ? window(1180) : .dark, at: .card(80))
        try await until { demo.store[card: 80].value != nil && demo.store.shelf.result(ofCard: 80) != nil }
        try await stage.scroll()
        let heard = try await stage.heard()
        let request = description == "Description of the original request" ? description : title
        #expect(heard.contains { $0.label == "Details" } == (description != "absent"))
        if description != "absent" { #expect(heard.contains { $0.label.contains(request) }) }
        #expect(demo.store[card: 80].value?.card.title == title)
    }

    @Test(arguments: [false, true], [false, true])
    func titleFallbackHasNoInventedAuthorAndStandsOnlyUnderAResult(_ desk: Bool, _ hasResult: Bool) async throws {
        let title = "The original title without a known author"
        let demo = try await Demo(link: RequestTrailLink(title: title, hasResult: hasResult))
        let stage = try await Stage(
            Group {
                if desk { DeskPushed(session: demo.session, store: demo.store, place: .card(80)).environment(\.isDesk, true) }
                else { PhoneWork(session: demo.session, store: demo.store, number: 80, tab: .chats) }
            }, of: demo.session, desk ? window(1180) : .dark, at: .card(80))
        try await until { demo.store[card: 80].value != nil && demo.store.shelf.results.value != nil }
        try await stage.scroll()
        let heard = try await stage.heard()
        // Selectable Mac text includes the inline suffix in its value.
        // The phone speaks the number through the adjacent action.
        let titles = heard.filter {
            $0.label == title || (desk && !hasResult && $0.label == "\(title)\u{a0}#80")
        }
        let titleFrames = Set(titles.map { $0.frame.debugDescription })
        #expect(titleFrames.count == 1, "one drawn title in \(heard.map(\.label))")
        #expect(!heard.contains { $0.label == "What the card asks for, written by you" })
        if hasResult { #expect(heard.contains { $0.label == "What the card asks for" }) }
    }

    @Test(arguments: [false, true], [ColorScheme.dark, .light])
    func resultToRequestToWork(_ desk: Bool, _ scheme: ColorScheme) async throws {
        let demo = try await Demo(link: RequestTrailLink(title: "Original long request to refund individual items without losing the rest of the order"))
        let at = Whereabouts()
        demo.store.show([.results])
        await demo.store.settled()
        let result = try #require(demo.store.shelf.result(ofCard: 80))
        let resultStage = try await Stage(
            ChatResultBubble(store: demo.store, result: result), of: demo.session,
            desk ? window(1180, scheme) : Setting(name: "phone", scheme: scheme), at)
        try #require(try await resultStage.heard().first { $0.role == "AXButton" && $0.label.contains(result.words) }).press()
        #expect(at.open[.chats]?.last == .card(80))
        let page = try await Stage(
            Group {
                if desk { DeskPushed(session: demo.session, store: demo.store, place: .card(80)).environment(\.isDesk, true) }
                else { PhoneWork(session: demo.session, store: demo.store, number: 80, tab: .chats) }
            }, of: demo.session, desk ? window(1180, scheme) : Setting(name: "phone", scheme: scheme), at, at: .card(80))
        try await until { demo.store[card: 80].value != nil }
        try await page.scroll()
        #expect(try await page.heard().contains { $0.label.contains("Original long request") })
        try page.picture().keep("348-\(desk ? "mac" : "phone")-request-\(scheme)")
    }
}
