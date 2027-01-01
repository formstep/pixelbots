import ForgeWire
import SwiftUI
import Testing

@testable import ForgeLink
@testable import ForgeStore
@testable import ForgeText
@testable import ForgeUI

/// Only the three real tabs and the pages reached within them.
struct Scene: Hashable, CustomTestStringConvertible {
    let name: String
    let tab: Tabs
    var place: Place?
    var testDescription: String { name }
    var hasPrompt: Bool { self == .chats }
    static let chats = Scene(name: "chat", tab: .chats)
    static let projects = Scene(name: "projects", tab: .projects)
    static let bots = Scene(name: "bots", tab: .bots)
    static func project(_ name: String) -> Scene {
        Scene(name: "project", tab: .projects, place: .project(name))
    }
    static let shop = project("shop")
    static let bot = Scene(name: "bot", tab: .bots, place: .bot("backend-developer"))
    static let used = Scene(name: "used", tab: .chats, place: .used)
    static let all = [chats, projects, bots, shop, bot, used]
}

/// Supersedes pictures of the removed conversation list, Waiting, Activity
/// and Used tabs. Exact ask refusal proofs live in PhoneAsk and PhoneTray.
@MainActor @Suite(.serialized) struct Pictures {
    @Test func theThreeTabsKeepTheirDockThroughFirstLoad() async throws {
        let session = Session(link: StagedLink(held: [.botList, .projectList, .approvalList, .boardShow, .runList, .channelHistory]), clock: .demo(), grace: .zero)
        session.start()
        try await until { session.shown != nil }
        for tab in Tabs.allCases {
            let stage = try await Stage(FirstScreen(session: session, tab: tab), of: session, .dark, at(tab))
            #expect(try await stage.heard().contains { $0.role == "AXTabGroup" })
        }
    }

    @Test func aFactoryWithoutBotsCannotSend() async throws {
        let session = try await Demo(link: StagedLink(answers: [.botList: "[]", .runList: "[]", .approvalList: "[]"])).session
        let stage = try await stage(.chats, session, .dark)
        #expect(try await !stage.heard().contains { $0.role == "AXTextField" })
    }

    @Test func aFailedReadKeepsKnownProjectsAndOffersRetry() async throws {
        let link = StagedLink()
        let demo = try await Demo(link: link)
        let words = "the factory acme is being loaded again; try in a moment"
        link.refuse(.projectList, words)
        demo.store.retry([.projects])
        await demo.session.settled()
        let stage = try await stage(.projects, demo.session, .dark)
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label == words })
        #expect(heard.contains { $0.label == "Try again" })
        #expect(heard.contains { $0.label.hasPrefix("shop,") })
    }

    @Test(arguments: [Why.macAway, .relayAway, .offline, .tooMany])
    func theReachLineRemainsAndAnswersAreOff(why: Why) async throws {
        let link = StagedLink()
        let demo = try await Demo(link: link)
        link.lose(why)
        try await until { demo.session.reach != nil }
        for scene in [Scene.chats, .projects, .bots, .shop] {
            let stage = try await stage(scene, demo.session, .dark)
            let heard = try await stage.heard()
            let head = try #require(demo.session.reach).head
            #expect(heard.contains { $0.label.hasPrefix(head) })
            #expect(heard.filter { $0.label.hasSuffix("asks for Face ID") }.allSatisfy { !$0.isOn })
        }
    }

    static let oneProject = """
        [{"name": "shop", "about": "The web shop", "bots": [], "answers": "lead", "open": 0,
          "waits": false, "last_at_ms": 0, "quiet": false, "main": true}]
        """
    static let noCards = """
        {"columns": [{"column": "backlog", "starts": []}], "cards": []}
        """
    static let noRoutines = """
        {"host": null, "here": true, "this_mac": "m", "paused_at_ms": null, "routines": []}
        """

    func expectOneLine(_ drawn: Drawn, _ setting: Setting, _ scene: Scene) {
        #expect(abs(drawn.promptHeight(setting.scheme) - (scene.hasPrompt ? Phone.promptHeight : 0)) <= 1)
    }

    func at(_ tab: Tabs) -> Whereabouts {
        let whereabouts = Whereabouts()
        whereabouts.tap(tab)
        return whereabouts
    }

    func stage(_ scene: Scene, _ session: Session, _ setting: Setting) async throws -> Stage {
        let whereAt = at(scene.tab)
        if let store = session.shown { whereAt.questions(in: store).later() }
        if let place = scene.place {
            return try await Stage(PushedScreen(session: session, place: place, tab: scene.tab),
                of: session, setting, whereAt, at: place)
        }
        return try await Stage(FirstScreen(session: session, tab: scene.tab), of: session, setting, whereAt)
    }
}
