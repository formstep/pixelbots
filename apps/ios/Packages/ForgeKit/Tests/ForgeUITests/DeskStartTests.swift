#if os(macOS)
import ForgeDemo
import ForgeText
import SwiftUI
import Synchronization
import Testing

@testable import ForgeLink
@testable import ForgeStore
@testable import ForgeUI

/// The Mac app before it has a factory, and with one that's on another Mac.
@MainActor
@Suite(.serialized, .timeLimit(.minutes(5))) struct DeskStarts {
    private static let window = Setting(
        name: "desk", screen: CGSize(width: 1_000, height: 700), foot: 0, head: 0)
    private let none = Session(link: DemoLink(), clock: .demo())
    private let defaults = UserDefaults(suiteName: "forge-desk-start-\(UUID().uuidString)")!

    private final class Keeper: MacKeeper {
        let mac: Mutex<KeptMac?>
        let asked = Mutex<[String]>([])
        let refuses: Bool

        init(_ mac: KeptMac? = nil, refuses: Bool = false) {
            self.mac = Mutex(mac)
            self.refuses = refuses
        }

        func reading(of text: String) -> CodeReading { text == "FORGE1:x" ? .code : .none }

        func current() async throws(KeysEnd) -> KeptMac? {
            asked.withLock { $0.append("current") }
            return mac.withLock(\.self)
        }

        func pair(
            with text: String, show: @escaping @Sendable (String) async -> Void
        ) async throws(PairingEnd) {
            asked.withLock { $0.append("pair") }
            await show("482913")
            while !Task.isCancelled { try? await Task.sleep(for: .milliseconds(20)) }
            throw .left
        }

        func forget() async throws {
            asked.withLock { $0.append("forget") }
            if refuses { throw KeysEnd.closed }
            mac.withLock { $0 = nil }
        }
    }

    private func start(_ keeper: Keeper, here: @escaping () -> Session) async throws -> Stage {
        let forges = DeskForges(
            here: here, demo: { Session(link: DemoLink(), clock: .demo()) },
            away: Entry(keeper, clock: .demo()))
        return try await Stage(
            DeskStart(forges, keptIn: defaults).environment(\.isDesk, true), of: none, Self.window)
    }

    private func press(_ name: String, on stage: Stage) async throws {
        try #require(try await stage.heard().first { $0.role == "AXButton" && $0.label.hasPrefix(name) })
            .press()
        try await stage.settle()
    }

    private func labels(_ stage: Stage) async throws -> [String] {
        try await stage.heard().map(\.label)
    }

    @Test func nothingIsConnectedToBeforeYouChose() async throws {
        let keeper = Keeper()
        var opened = 0
        let stage = try await start(keeper) {
            opened += 1
            return Session(link: DemoLink(), clock: .demo())
        }
        #expect(try await labels(stage).contains("Where should Pixelbots run?"))
        #expect(opened == 0 && keeper.asked.withLock(\.isEmpty))
        #expect(defaults.string(forKey: "forge") == nil)
        try await press("On this Mac", on: stage)
        #expect(opened == 1 && keeper.asked.withLock(\.isEmpty))
        #expect(defaults.string(forKey: "forge") == "here")
    }

    @Test func aCodePairsAndIsNeverReadOut() async throws {
        let keeper = Keeper()
        let entry = Entry(keeper, clock: .demo())
        let stage = try await Stage(
            DeskAway(entry: entry).environment(\.isDesk, true), of: none, Self.window)
        await entry.settled()
        try await stage.settle()
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label == "Pair with your other Mac" })
        #expect(!heard.contains { $0.label.contains("phone") })
        try stage.picture().keep("desk-pair")
        entry.pair(with: "FORGE1:x")
        try await until { entry.pairing == .digits("482913") }
        try await stage.settle()
        let digits = try await labels(stage)
        #expect(digits.contains("Is this the number on the other Mac?"))
        #expect(digits.contains("4 8 2, 9 1 3"))
        #expect(digits.contains { $0.contains("say yes there") })
        try stage.picture().keep("desk-pair-digits")
        let light = {
            try await Stage(
                DeskAway(entry: entry).environment(\.isDesk, true), of: none,
                Self.window.with { $0.scheme = .light })
        }
        try await light().picture().keep("desk-pair-digits-light")
        try await press("Cancel", on: stage)
        await entry.settled()
        try await stage.settle()
        #expect(try await labels(stage).contains("Pair with your other Mac"))
        try await light().picture().keep("desk-pair-light")
    }

    /// Through the relay there's nothing behind these.
    @Test func whatOnlyTheOtherMacCanDoIsntOffered() async throws {
        let mac = KeptMac(name: "Studio", number: 3, link: StagedLink())
        let entry = Entry(Keeper(mac), clock: .demo())
        let stage = try await Stage(
            DeskAway(entry: entry).environment(\.isDesk, true), of: none, Self.window)
        try await until { entry.paired?.session.shown?.bots.value != nil }
        try await stage.settle()
        let heard = try await labels(stage)
        #expect(heard.contains { $0.hasPrefix("lead, chat,") })
        #expect(!heard.contains("Knowledge"))
        #expect(heard.contains("New project") && heard.contains("New bot"))
        try stage.picture().keep("desk-away")
    }

    @Test func aKeyThatStaysIsSaid() async throws {
        let mac = KeptMac(name: "Studio", number: 3, link: StagedLink())
        let entry = Entry(Keeper(mac, refuses: true), clock: .demo())
        entry.cameToFront()
        await entry.settled()
        await entry.forget()
        #expect(entry.couldntForget && entry.paired != nil)
        #expect(DeskForget.forgets.contains("remove it in Pixelbots’ Settings there"))
    }

    /// An ask that came from another Mac is answered there: here it says so,
    /// and has no button of the Mac app's own.
    @Test func anAskFromAfarHasNoAnswerOfThisMacs() async throws {
        let session = Session(link: StagedLink(), clock: .demo())
        session.start()
        try await until { session.shown?.asks.value != nil }
        let store = try #require(session.shown)
        let info = try #require(store.waitingAsks.first { $0.id == 41 })
        let seen = Seen(store, at: Moment(session.clock.now(), calendar: session.clock.calendar), isAway: false)
        let stage = try await Stage(
            DeskAsk(info: info, store: store, seen: seen)
                .environment(\.isDesk, true).environment(\.device, .away),
            of: session, Self.window)
        try await Task.sleep(for: Desk.rest * 2)
        let heard = try await stage.heard()
        #expect(!heard.contains { $0.label.contains("Allow") || $0.label.contains("Deny") })
        #expect(heard.contains { $0.label.contains("the Mac that runs Pixelbots") }, "\(heard.map(\.label))")
        try stage.picture().keep("desk-ask-away")
    }

    /// A mention needs no key, on a Mac that's paired like a phone too.
    @Test func aMentionFromAfarIsAnsweredHere() async throws {
        let mention = """
            [{"id": 7, "status": "pending", "run": null, "requested_by": "qa", "answer": null,
              "channel": "shop", "created_at_ms": 1798109000000,
              "ask": {"kind": "mention", "bot": "qa", "channel": "shop", "run": 1, "text": "@you"}}]
            """
        let link = StagedLink(
            answers: [.approvalList: mention, .approvalResolve: "{}"], writesOnce: true,
            answerMeans: .unsigned)
        let session = Session(link: link, clock: .demo())
        session.start()
        try await until { session.shown?.asks.value != nil }
        let store = try #require(session.shown)
        let info = try #require(store.waitingAsks.first)
        let seen = Seen(store, at: Moment(session.clock.now(), calendar: session.clock.calendar), isAway: false)
        let ask = DeskAsk(info: info, store: store, seen: seen)
            .environment(\.isDesk, true).environment(\.device, .away)
        let light = Self.window.with { $0.scheme = .light }
        try await Stage(ask, of: session, light).picture().keep("desk-mention-away-light")
        let stage = try await Stage(ask, of: session, Self.window)
        // A click in its first moment was meant for what was there before.
        try await Task.sleep(for: Desk.rest * 2)
        let heard = try await stage.heard()
        try stage.picture().keep("desk-mention-away-dark")
        #expect(heard.contains { $0.label == "Dismiss it" && $0.isOn })
        link.answer(.approvalList, "[]")
        try #require(heard.first { $0.label == "Seen" && $0.isOn }).press()
        try await until { store.asks.value == [] }
        #expect(link.calls.count { $0 == .approvalResolve } == 1)
    }
}
#endif
