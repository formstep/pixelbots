#if os(macOS)
import AppKit
import ForgeDemo
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

@MainActor @Suite(.serialized) struct DeskFactoryTests {
    @Test func dogfoodKeepsItsOwnSocketAndHome() {
        let config = Dogfood.configuration(in: "/code/Pixelbots")
        #expect(config.createsNewApplicationInstance)
        #expect(config.arguments == ["-socket", "/code/Pixelbots/.dogfood/home/forged.sock"])
        #expect(config.environment["FORGE_HOME"] == "/code/Pixelbots/.dogfood/home")
        #expect(config.environment["FORGE_NO_LAUNCHD"] == "1")
        #expect(config.environment["FORGE_DOGFOOD_WINDOW"] == "1")
        #expect(!Dogfood.isRunning(in: "/missing-pixelbots-repository"))
    }

    @Test func oneFactoryIsStillListedOnThePhone() async throws {
        let demo = try await Demo(link: StagedLink(answers: [
            .factoryList: #"[{"id":"acme","name":"Acme","state":"ok"}]"#
        ]))
        let stage = try await Stage(
            PhoneMenu(session: demo.session, pairAgain: nil, usage: {}, settings: {})
                .environment(Whereabouts()), of: demo.session)
        let button = try #require(try await stage.heard().first { $0.role == "AXMenuButton" })
        let menu = try await stage.openMenu(button)
        #expect(menu.item(withTitle: "Acme") != nil)
        #expect(menu.item(withTitle: "How to add a repository") != nil)
    }

    @Test(arguments: [true, false])
    func nativeMenuIconsAndLocalKnowledge(_ local: Bool) async throws {
        let demo = try await (local ? Demo() : Demo(link: StagedLink()))
        var opened: DeskPlace?
        let stage = try await Stage(
            DeskFactory(session: demo.session)
                .environment(\.managesFactories, local)
                .environment(\.deskDestination, Handed { opened = $0 }),
            of: demo.session)
        let button = try #require(try await stage.heard().first { $0.role == "AXMenuButton" })
        let menu = try await stage.openMenu(button)
        let items = menu.items.filter { !$0.isSeparatorItem }
        #expect(items.contains { $0.title == "Routines" })
        #expect(items.contains { $0.title == "Settings" })
        #expect(items.contains { $0.title == "Used today" })
        #expect(items.allSatisfy { $0.image != nil }, "\(items.map(\.title))")
        #expect(items.allSatisfy { $0.preferredImageVisibility == .visible })
        #expect((menu.item(withTitle: "Dogfood") != nil) == local)
        #expect((menu.item(withTitle: "New factory…") != nil) == local)
        #expect((menu.item(withTitle: "Knowledge") != nil) == local)
        if local {
            menu.performActionForItem(at: try #require(menu.items.firstIndex { $0.title == "Knowledge" }))
            #expect(opened == .knowledge)
        } else {
            menu.performActionForItem(at: try #require(menu.items.firstIndex { $0.title == "Routines" }))
            #expect(opened == .routines)
        }
    }

    @Test(arguments: ["bot:tester", "memory:tester", "about:tester"])
    func aPairedMacHasNoLocalBotActions(_ opening: String) async throws {
        let session = Session(link: StagedLink(isWriting: false), clock: .demo())
        let stage = try await Stage(DeskView(session: session, opening: opening), of: session,
                                    Setting(name: "desk", screen: CGSize(width: 1180, height: 780), foot: 0, head: 0))
        let heard = try await stage.heard()
        let store = try #require(session.shown)
        #expect(!store.shelf[memories: "tester"].isSettled)
        #expect(!store.shelf[about: "tester"].isSettled)
        #expect(heard.contains { $0.label == "Write to tester" })
        #expect(heard.contains { $0.label == "tester" && $0.role == "AXStaticText" })
        #expect(!heard.contains { $0.role == "AXMenuButton" && $0.frame.minX >= Desk.sidebar.ideal })
    }
}

extension Stage {
    func openMenu(_ button: Heard) async throws -> NSMenu {
        let tracking = Tracking()
        let center = NotificationCenter.default
        center.addObserver(tracking, selector: #selector(Tracking.opened), name: NSMenu.didBeginTrackingNotification, object: nil)
        defer { center.removeObserver(tracking) }
        button.press()
        try await settle()
        return try #require(tracking.menu)
    }

    @MainActor private final class Tracking: NSObject {
        var menu: NSMenu?
        @objc func opened(_ note: Notification) {
            menu = note.object as? NSMenu
            menu?.cancelTracking()
        }
    }
}
#endif
