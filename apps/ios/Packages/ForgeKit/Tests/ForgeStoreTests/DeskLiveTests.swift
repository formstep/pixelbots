#if os(macOS)
import ForgeLink
import ForgeText
import ForgeWire
import Foundation
import Testing

@testable import ForgeStore

private let socket = ProcessInfo.processInfo.environment["FORGE_DESK_SOCKET"]

/// Everything only the Mac app asks for and does, with a real forged over
/// its socket. `apps/mac/scripts/live.sh` makes one up and runs these; it has
/// a project `shop`, a card, the starter routines and `look`.
@MainActor
@Suite(.serialized, .enabled(if: socket != nil, "apps/mac/scripts/live.sh runs it"))
struct DeskLiveTests {
    private func open() async throws -> (Session, FactoryStore) {
        let link = LocalLink(socket: try #require(socket), client: "forge-mac/test", mac: "test")
        let session = Session(link: link, clock: .phone)
        session.start()
        try await until { session.shown != nil && session.reach == nil }
        #expect(session.stop == nil)
        return (session, try #require(session.shown))
    }

    private func until(_ isSo: () -> Bool) async throws {
        for _ in 0..<600 where !isSo() { try await Task.sleep(for: .milliseconds(20)) }
        #expect(isSo())
    }

    @Test func everyPageIsRead() async throws {
        let (session, store) = try await open()
        defer { session.end() }
        store.show([
            .bots, .projects, .runs, .asks, .boards, .board(project: "shop"), .routines, .usage,
            .card(1), .fires(of: "look"), .documents, .files(project: "shop"), .results,
            .memories(of: "backend-developer"), .about("backend-developer"), .settings, .atOnce,
        ])
        await store.settled()
        #expect(store.bots.value?.contains { $0.id == "backend-developer" } == true)
        #expect(store[board: "shop"].value?.cards.map(\.number) == [1])
        #expect(store[card: 1].value?.card.title == "Export button")
        let routines = try #require(store.routines.value?.routines)
        #expect(routines.map(\.name) == ["card-retro", "look", "weekly-audit"])
        for name in ["card-retro", "weekly-audit"] {
            #expect(routines.first(where: { $0.name == name })?.switch == .known(.off))
        }
        #expect(store[fires: "look"].value == [])
        #expect(store.shelf[files: "shop"].value?.isEmpty == true)
        #expect(store.shelf[memories: "backend-developer"].value?.gone.isEmpty == true)
        let about = try #require(store.shelf[about: "backend-developer"].value)
        #expect(!about.told.isEmpty && about.rules.contains { $0.what == "read files" })
        #expect(about.rules.allSatisfy { RuleAbout.Mode(rawValue: $0.mode.text) != nil })
        #expect(store.shelf.settings.value != nil)
        #expect(store.shelf.atOnce.value != nil)
        for problem in [
            store.bots.problem, store.projects.problem, store.runs.problem, store.asks.problem,
            store.boards.problem, store.usage.problem, store.shelf.documents.problem,
        ] {
            #expect(problem == nil)
        }
        let glossary = try #require(store.shelf.documents.value?.first)
        store.show([.document(glossary.id)])
        await store.settled()
        #expect(store.shelf[document: glossary.id].value?.text.isEmpty == false)
    }

    /// From nothing to a factory whose lead has spoken, which it does once
    /// you've said whether it may read your code. It goes beside the socket,
    /// in the throwaway folder.
    @Test func aFactoryIsMadeAndItsLeadStartsWithYourAnswer() async throws {
        let (session, _) = try await open()
        defer { session.end() }
        let home = URL(filePath: try #require(socket)).deletingLastPathComponent().deletingLastPathComponent()
        let new = NewFactory(home: home)
        new.code = home.appending(path: "shop")
        #expect(await new.make(in: session), "\(new.problem ?? "")")
        let store = try #require(session.stores["shop"])
        session.choose("shop")
        try await until { store.isConnected && store.bots.value?.map(\.id) == ["lead"] }
        store.show([.chat(.lead), .asks, .runs])
        try await until { store.asks.value?.count == 1 && store.chat(.lead).isRead }
        let ask = try #require(store.asks.value?.first)
        guard case .readCode(let its) = ask.ask else { Issue.record("\(ask.ask)"); return }
        #expect(its.bot == "lead" && its.folder.hasSuffix("/shop"), "\(its)")
        #expect(store.runs.value?.isEmpty == true)
        #expect(await store.answer(ask.id, .once) == nil)
        try await until { store.chat(.lead).messages.contains { $0.authorKind == .known(.bot) } }
        try await until { store.asks.value?.isEmpty == true }
        // The same folder isn't taken twice.
        #expect(await new.make(in: session) == false)
    }

    /// Read from its repository, narrowed, and added as it was shown.
    @Test func aTemplateIsLookedAtAndAdded() async throws {
        let (session, store) = try await open()
        defer { session.end() }
        let shared = URL(filePath: try #require(socket)).deletingLastPathComponent().deletingLastPathComponent()
            .appending(path: "shared").path
        let none = try #require(store.installing(shared))
        none.look()
        await none.settled()
        #expect(none.stage == .asks && none.problem?.contains("isn't a template") == true)
        let its = try #require(store.installing(shared))
        its.folder = "retro"
        its.look()
        await its.settled()
        guard case .shown(let seen) = its.stage else { Issue.record("\(its.problem ?? "")"); return }
        #expect(seen.refused == [])
        #expect(seen.bots.map(\.id) == ["recap"] && seen.files.count == 4)
        let rules = try #require(seen.rules(of: "recap"))
        let more = rules.replacing(#"write = "ask""#, with: #"write = "always""#)
        #expect(await its.narrow("recap", to: more) != nil)
        #expect(its.stage == .shown(seen))
        let less = rules.replacing(#"write = "ask""#, with: #"write = "never""#)
        #expect(await its.narrow("recap", to: less) == nil)
        its.install()
        await its.settled()
        guard case .installed(let installed) = its.stage else { Issue.record("\(its.problem ?? "")"); return }
        #expect(installed.switchedOff == ["look-back"])
        try await until { store.bots.value?.contains { $0.id == "recap" } == true }
        // It's there now, so it isn't added twice.
        let again = try #require(store.installing(shared))
        again.folder = "retro"
        again.look()
        await again.settled()
        guard case .shown(let there) = again.stage else { Issue.record("\(again.problem ?? "")"); return }
        #expect(!there.refused.isEmpty)
    }

    @Test func forgeLooksItselfOverAndACardGoesItsWay() async throws {
        let (session, store) = try await open()
        defer { session.end() }
        store.show([.snapshots, .workflows, .checks, .status, .card(1), .documents])
        await store.settled()
        #expect(store.shelf.snapshots.value == [])
        #expect(store.shelf.checks.value?.contains { $0.status == .known(.ok) } == true)
        #expect(store.shelf.status.value?.version.isEmpty == false)
        let way = try #require(CardWay.ways(store.shelf.workflows.value ?? []).first)
        let card = try #require(store[card: 1].value?.card)
        #expect(await store.set(card, workflow: way.id) == nil)
        await store.settled()
        #expect(store[card: 1].value?.card.workflow == way.id)
        // The one you saw has changed since.
        #expect(await store.set(card, workflow: nil) != nil)
        let now = try #require(store[card: 1].value?.card)
        #expect(await store.set(now, workflow: nil) == nil)
        let glossary = try #require(store.shelf.documents.value?.first)
        #expect(await store.pin(glossary, !glossary.pinned) == nil)
        await store.settled()
        #expect(store.shelf.documents.value?.first { $0.id == glossary.id }?.pinned == !glossary.pinned)
        #expect(await store.pin(glossary, glossary.pinned) == nil)
    }

    /// `attic` is there for this alone.
    @Test func aProjectIsDeletedAndTheMainOneIsnt() async throws {
        let (session, store) = try await open()
        defer { session.end() }
        store.show([.projects, .boards, .board(project: "attic")])
        await store.settled()
        let main = try #require(store.projects.value?.first { $0.main })
        guard case .refused(_, let why) = await store.deletion(of: .project(main.name)) else {
            Issue.record("the main project can go")
            return
        }
        #expect(why.contains("the main project"))
        guard case .project(let what) = await store.deletion(of: .project("attic")) else {
            Issue.record("attic can't go")
            return
        }
        #expect((what.cards, what.open, what.files) == (1, 0, 0))
        #expect(await store.delete(.project("attic")) == nil)
        try await until { store.projects.value != nil && store.project("attic") == nil }
        await store.settled()
        #expect(store[board: "attic"].value == nil)
        #expect(await store.delete(.project("attic")) != nil, "it's gone already")
        #expect(store.project("shop") != nil)
    }

    /// The routine `look` starts tester, and the workflow `feature` backend-developer.
    @Test func aBotIsDeletedUnlessSomethingNeedsIt() async throws {
        let (session, store) = try await open()
        defer { session.end() }
        store.show([.bots, .projects])
        await store.settled()
        for (bot, says) in [
            ("lead", "It leads the factory. Make another bot the lead first."),
            ("tester", "The routine look names it. Ask a bot to change that first."),
            ("backend-developer", "The workflow feature needs it. Ask a bot to change that first."),
        ] {
            #expect(await store.deletion(of: .bot(bot)) == .refused(.bot(bot), why: says))
            #expect(await store.delete(.bot(bot)) == .failed(says))
        }
        let look = try #require(store.looks["code-reviewer"])
        guard case .bot(let what) = await store.deletion(of: .bot("code-reviewer")) else {
            Issue.record("code-reviewer can't go")
            return
        }
        #expect(what.folder == "bots/code-reviewer" && what.committed && !what.uncommitted)
        #expect((what.memories, what.backups, what.cards) == (0, false, 0))
        #expect(await store.delete(.bot("code-reviewer")) == nil)
        try await until { store.bots.value?.contains { $0.id == "code-reviewer" } == false }
        try await until { store.looks["code-reviewer"] == look }
        #expect(await store.delete(.bot("code-reviewer")) == .failed("there's no bot `code-reviewer`"))
    }

    @Test func servicesAndSecretsAreRead() async throws {
        let (session, store) = try await open()
        defer { session.end() }
        store.show([.secrets, .servers, .phones])
        await store.settled()
        #expect(store.shelf.secrets.value != nil && store.shelf.secrets.problem == nil)
        #expect(store.shelf.servers.value != nil && store.shelf.servers.problem == nil)
        // A secret no bot is given isn't kept.
        #expect(await store.set(secret: "NOT_NAMED", to: "a-long-value") != nil)
    }

    @Test func whatYouSetIsSet() async throws {
        let (session, store) = try await open()
        defer { session.end() }
        store.show([.routines, .settings, .atOnce])
        #expect(await store.set(goesOnAfterLimit: false) == nil)
        #expect(await store.set(botsAtOnce: 2) == nil)
        #expect(await store.set("look", isOn: false) == nil)
        #expect(await store.set(routinesPaused: true) == nil)
        await store.settled()
        #expect(store.shelf.settings.value?.goOnAfterLimit == false)
        #expect(store.shelf.atOnce.value?.runs == 2)
        #expect(store.routines.value?.routines.first(where: { $0.name == "look" })?.switch == .known(.off))
        #expect(store.routines.value?.pausedAtMs != nil)
        #expect(await store.set(routinesPaused: false) == nil)
        #expect(await store.set("look", isOn: true) == nil)
        #expect(await store.set("nothing", isOn: true) != nil)
    }

    @Test func aRoutineStartsAndItsRunIsRead() async throws {
        let (session, store) = try await open()
        defer { session.end() }
        store.show([.runs, .routines, .fires(of: "look")])
        #expect(await store.start("look") == nil)
        try await until { store.runs.value?.contains { $0.routine == "look" && $0.hasEnded } == true }
        let run = try #require(store.runs.value?.first { $0.routine == "look" })
        store.show([.run(run.number), .fires(of: "look")])
        await store.settled()
        #expect(store[run: run.number].value?.run.bot == "tester")
        #expect(store[fires: "look"].value?.first?.run?.number == run.number)
        // It has ended, so forged says why it can't go on.
        #expect(await store.goOn(with: run) != nil)
    }

    @Test func aCardsWorkIsAcceptedAndAChatAnswered() async throws {
        let (session, store) = try await open()
        defer { session.end() }
        #expect(await store.takeBack(card: 1) != nil, "nothing of it is on its way in")
        let talk = Talk.card(1)
        store.show([.asks, .runs, .card(1), .chat(talk)])
        let sent = await store.send("@backend-developer build it", to: talk)
        guard case .posted = sent else {
            Issue.record("\(sent)")
            return
        }
        try await until {
            store.chat(talk).messages.contains { $0.author == "backend-developer" }
        }
        await store.settled()
        for ask in store.asks.value ?? [] {
            #expect(await store.answer(ask.id, .deny) == nil, "\(ask)")
        }
        #expect(await store.answer(9_999, .once) != nil)
    }
}
#endif
