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
            PhoneFactoryChoices(session: demo.session, pairAgain: nil, usage: {}, settings: {}, close: {}, help: {})
                .environment(Whereabouts()), of: demo.session)
        let rows = try await stage.heard().filter { $0.role == "AXButton" }
        #expect(rows.contains { $0.label.hasPrefix("Acme") && $0.isSelected })
        #expect(rows.contains { $0.label == "Add repository" })
    }

    @Test(arguments: [true, false])
    func choicesKeepTheSameLeadingEdgeAndShowSelection(_ desk: Bool) async throws {
        let demo = try await Demo()
        let stage = try await Stage(
            Group {
                if desk { DeskFactoryChoices(session: demo.session, close: {}, add: {}, dogfood: {}) }
                else {
                    PhoneFactoryChoices(session: demo.session, pairAgain: nil, usage: {}, settings: {}, close: {}, help: {})
                        .environment(Whereabouts())
                }
            }
            .environment(\.isDesk, desk).environment(\.managesFactories, desk),
            of: demo.session)
        let rows = try await stage.heard().filter { $0.role == "AXButton" }
        try stage.picture().keep(desk ? "factory-panel-mac" : "factory-panel-phone")
        let active = try #require(rows.first { $0.label.hasPrefix("acme") })
        let other = try #require(rows.first { $0.label.hasPrefix("notes-app") })
        #expect(active.isSelected && !other.isSelected)
        #expect(active.frame.minX == other.frame.minX && active.frame.maxX == other.frame.maxX)
        #expect(desk || other.frame.height >= Space.tap)
        #expect(rows.contains { $0.label.contains("forge.toml is missing") })
        other.press()
        try await stage.settle()
        #expect(demo.session.shown?.id == "notes-app")
        #expect(try await stage.heard().contains { $0.label.hasPrefix("notes-app") && $0.isSelected })
    }

    @Test(arguments: [Setting.narrow, .ax5])
    func aLongFactoryListScrollsToTheLastAction(_ setting: Setting) async throws {
        let names = (1...16).map { #"{"id":"team-\#($0)","name":"Team number \#($0)","state":"ok"}"# }
        let demo = try await Demo(link: StagedLink(answers: [
            .factoryList: #"[{"id":"acme","name":"Acme","state":"ok"},"# + names.joined(separator: ",") + "]"
        ]))
        let stage = try await Stage(
            PhoneFactoryChoices(session: demo.session, pairAgain: nil, usage: {}, settings: {}, close: {}, help: {})
                .environment(Whereabouts()), of: demo.session, setting)
        #expect(try await stage.scroll() > 0)
        let last = try #require(try await stage.heard().first { $0.label == "Add repository" })
        #expect(last.frame.minY >= 0 && last.frame.maxY <= setting.screen.height)
        try stage.picture().keep("factory-many-\(setting.name)")
    }

    @Test(arguments: [true, false])
    func factoryActionsAndLocalKnowledge(_ local: Bool) async throws {
        let demo = try await (local ? Demo() : Demo(link: StagedLink()))
        var opened: DeskPlace?
        let stage = try await Stage(
            DeskFactoryChoices(session: demo.session, close: {}, add: {}, dogfood: {})
                .environment(\.managesFactories, local)
                .environment(\.deskDestination, Handed { opened = $0 }),
            of: demo.session)
        let items = try await stage.heard().filter { $0.role == "AXButton" }
        let labels = items.map(\.label)
        for title in ["Routines", "Settings", "Used today"] { #expect(labels.contains(title)) }
        for title in ["Dogfood", "New factory…", "Knowledge"] { #expect(labels.contains(title) == local) }
        let action = try #require(items.first { $0.label == (local ? "Knowledge" : "Routines") })
        action.press()
        #expect(opened == (local ? .knowledge : .routines))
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
