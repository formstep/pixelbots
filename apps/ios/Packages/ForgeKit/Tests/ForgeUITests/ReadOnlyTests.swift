import ForgeText
import ForgeWire
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

/// The app on a factory it can only read, as the real one is until milestone
/// I7 (apps/ios/DESIGN.md, Before the app can send).
@MainActor
@Suite(.serialized) struct ReadOnly {
    private static let says = "Write on your Mac for now"
    /// So high that all of it is on the screen.
    private static let whole = Setting.dark.with {
        $0.name = "whole"
        $0.screen.height = 2_000
    }
    private static let pages: [Scene] = Scene.all + [
        Scene(name: "factory-chat", tab: .bots, place: .factorysChat),
        Scene(name: "chat", tab: .projects, place: .chat("shop")),
        card(80), card(83), card(85), card(86), card(88),
    ]

    private static func card(_ number: Int) -> Scene {
        Scene(name: "card-\(number)", tab: .projects, place: .card(number))
    }

    private func stage(
        _ scene: Scene, _ session: Session, _ setting: Setting = .dark
    ) async throws -> Stage {
        try await Pictures().stage(scene, session, setting)
    }

    /// Whatever is tapped, the Mac is only ever asked to read.
    @Test func noScreenWrites() async throws {
        let link = StagedLink(canSend: false)
        let session = try await Demo(link: link).session
        for scene in Self.pages {
            let heard = try await stage(scene, session, Self.whole).heard()
            #expect(!heard.contains { $0.role == "AXTextField" }, "\(scene)")
            #expect(!heard.contains { $0.label.hasPrefix("Stop") }, "\(scene)")
            for one in heard where one.role == "AXButton" && one.isOn { one.press() }
            await session.settled()
        }
        #expect(link.calls.contains(.approvalList), "else this shows nothing")
        #expect(link.calls.filter(\.isWrite) == [])
    }

    /// As high as the one you write in, in its place, and heard as one text.
    @Test func thePromptOnlySaysWhereToWrite() async throws {
        let writes = try await Demo().session
        let reads = try await Demo(link: StagedLink(canSend: false)).session
        for scene in Self.pages {
            for setting in [Setting.dark, .light] {
                let stage = try await stage(scene, reads, setting)
                let (heard, drawn) = (try await stage.heard(), try stage.picture())
                let said = heard.filter { $0.label == Self.says }
                #expect(said.map(\.role) == ["AXStaticText"], "\(scene)")
                #expect(!heard.contains { ["Send", "Add a picture"].contains($0.label) }, "\(scene)")
                #expect(drawn.promptHeight(setting.scheme) == Fixed.prompt, "\(scene)")
                let words = try #require(said.first).frame
                #expect(drawn.has(.muted, in: words, setting.scheme), "its words aren't dimmed")
                let bar = { (heard: [Stage.Heard]) in heard.first { $0.role == "AXTabGroup" }?.frame }
                let usual = try await self.stage(scene, writes, setting).heard()
                #expect(bar(heard) == bar(usual), "\(scene)")
                try drawn.keep("\(scene.name)-read-only-\(setting.name)")
            }
        }
    }

    @Test func aFactoryWithoutBotsHasNoPromptEither() async throws {
        let link = StagedLink(answers: [.botList: "[]", .runList: "[]"], canSend: false)
        let session = try await Demo(link: link).session
        let stage = try await stage(.projects, session)
        #expect(try await !stage.heard().contains { $0.label == Self.says })
        #expect(try stage.picture().promptHeight(.dark) == 0)
    }

    @Test func everyAnswerIsOffAndSaysWhere() async throws {
        let session = try await Demo(link: StagedLink(canSend: false)).session
        let light = Self.whole.with { ($0.name, $0.scheme) = ("whole-light", .light) }
        try await self.stage(.waiting, session, light).picture().keep("waiting-read-only-whole-light")
        let stage = try await stage(.waiting, session, Self.whole)
        try stage.picture().keep("waiting-read-only-whole-dark")
        let heard = try await stage.heard()
        let answers = ["Allow once, asks for Face ID", "Deny, asks for Face ID", "Not yet", "Answer in words"]
        for label in answers {
            let answer = try #require(heard.first { $0.label == label }, "\(label)")
            #expect(!answer.isOn, "\(label)")
        }
        #expect(heard.filter { $0.label == AskPage.cantYet }.count == 3, "under each ask")
        #expect(!heard.contains { $0.label.hasPrefix("Say what's missing") })
        #expect(heard.contains { $0.label.hasPrefix("Say it's done on your Mac") })
    }

    /// How a run goes stays, in a line as high as with its button. One that
    /// held only Stop goes.
    @Test func aRunsStateStaysWithoutItsStop() async throws {
        let session = try await Demo(link: StagedLink(canSend: false)).session
        // At the foot of the chat, where a lower line would stand lower.
        let line = { @MainActor (session: Session) in
            let heard = try await stage(Self.card(83), session).heard()
            return try #require(heard.last { $0.label.hasPrefix("working") }).frame.minY
        }
        #expect(try await line(session) == line(Demo().session))
        let asks = try await stage(Self.card(85), session).heard()
        let notice = try #require(asks.last { $0.label.contains("asks to run") }).frame
        let prompt = try #require(asks.first { $0.label == Self.says }).frame
        let between = asks.filter { $0.frame.minY >= notice.maxY && $0.frame.maxY <= prompt.minY }
        #expect(between.map(\.label) == [])
    }

    @Test func nothingAsksYouToWrite() async throws {
        let link = StagedLink(
            answers: [
                .projectList: Pictures.oneProject, .runList: "[]", .approvalList: "[]",
                .boardShow: Pictures.noCards, .routineList: Pictures.noRoutines,
                .channelHistory: "[]",
            ], canSend: false)
        let session = try await Demo(link: link).session
        for (scene, says) in [
            (Scene(name: "factory-chat", tab: .bots, place: .factorysChat), "Nothing here yet."),
            (.activity, "Nothing is going on."), (.shop, "No cards yet."),
        ] {
            let labels = try await stage(scene, session).heard().map(\.label)
            #expect(labels.contains(says), "\(scene): \(labels)")
        }
        let store = try #require(session.shown)
        try #require(store.leader.called != nil, "else this shows nothing")
        let project = try #require(store.projects.value?.first)
        let about = About(project: project, leader: store.leader, canSend: false)
        let heard = try await Stage(about, of: session).heard().map(\.label)
        #expect(
            heard.contains("These are the project's instructions: every bot follows them here."),
            "\(heard)")
    }
}
