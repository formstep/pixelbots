import ForgeLink
import ForgeWire
import Foundation
import Synchronization
import Testing

@testable import ForgeStore

/// A forged that reads one template, and keeps what it's asked.
private final class Shares: DeskLink {
    struct Hand {
        var refused: [String] = []
        /// What a narrowed bot keeps it from being installed for.
        var stops: [String] = []
        var refuses: String?
        var asked: [String] = []
    }
    let hand = Mutex(Hand())
    var states: AsyncStream<LinkState> { AsyncStream { _ in } }
    var notes: AsyncStream<Note> { AsyncStream { _ in } }
    let canSend = true
    var asked: [String] { hand.withLock(\.asked) }

    func connect() {}
    func close() {}
    func call(_ method: ForgeWire.Method, _ params: Data) async throws -> Data { throw LinkError.noAnswer }

    func call(_ method: DeskMethod, _ params: Data) async throws -> Data {
        let given = try #require(JSONSerialization.jsonObject(with: params) as? [String: Any])
        let sorted = try JSONSerialization.data(
            withJSONObject: given, options: [.sortedKeys, .withoutEscapingSlashes])
        let hand = hand.withLock {
            $0.asked.append("\(method.rawValue) \(String(decoding: sorted, as: UTF8.self))")
            return $0
        }
        if let why = hand.refuses {
            throw LinkError.refused(
                try Wire.decode(RpcError.self, from: Data(#"{"code":5,"message":"\#(why)"}"#.utf8)))
        }
        if method == .templateInstall {
            return Data(#"{"name":"web","commit":"4f2a","files":[],"switched_off":["nightly"]}"#.utf8)
        }
        let narrowed = given["narrowed"] as? [String: String] ?? [:]
        var bot: [String: Any] = [
            "id": "qa", "name": "QA", "description": "", "permissions": narrowed["qa"] ?? "all", "grants": [String](),
        ]
        if narrowed["qa"] != nil { bot["narrowed_from"] = "all" }
        return try JSONSerialization.data(withJSONObject: [
            "name": "web", "author": "", "version": "1", "description": "", "url": "https://x.test/t.git",
            "folder": "web", "commit": "4f2a", "digest": "sha256:ab", "bots": [bot], "skills": [String](),
            "routines": ["nightly"], "mcp": [Any](),
            "files": [["path": "bots/qa/bot.toml", "text": narrowed["qa"] ?? "all"]],
            "refused": hand.refused + (narrowed.isEmpty ? [] : hand.stops),
        ])
    }
}

@MainActor
@Suite(.timeLimit(.minutes(1))) struct InstallingTests {
    private let link = Shares()

    private func shown() async -> Installing {
        let its = Installing(link, factory: "acme", address: " https://x.test/t.git\n")
        its.folder = "web"
        its.look()
        await its.settled()
        return its
    }

    @Test func whatYouSawIsWhatIsInstalled() async throws {
        let its = await shown()
        #expect(link.asked == [
            #"template.preview {"factory":"acme","folder":"web","narrowed":{},"url":"https://x.test/t.git"}"#
        ])
        its.install()
        await its.settled()
        #expect(link.asked.last ==
            #"template.install {"commit":"4f2a","digest":"sha256:ab","factory":"acme","folder":"web","narrowed":{},"url":"https://x.test/t.git"}"#)
        guard case .installed(let installed) = its.stage else { Issue.record("\(its.stage)"); return }
        #expect(installed.switchedOff == ["nightly"])
    }

    @Test func nothingIsReadWithoutAnAddressNorInstalledUnseen() async {
        let its = Installing(link, factory: "acme", address: "  ")
        its.look()
        its.install()
        await its.settled()
        #expect(its.stage == .asks && link.asked.isEmpty)
    }

    @Test func oneThatCantBeInstalledIsnt() async {
        link.hand.withLock { $0.refused = ["there's a bot qa already"] }
        let its = await shown()
        its.install()
        await its.settled()
        #expect(link.asked.count == 1)
        its.back()
        #expect(its.stage == .asks)
    }

    @Test func aRefusalLeavesYouWhereYouWere() async {
        link.hand.withLock { $0.refuses = "it isn't a template" }
        let unread = await shown()
        #expect(unread.stage == .asks && unread.problem == "it isn't a template")
        link.hand.withLock { $0.refuses = nil }
        let its = await shown()
        let seen = its.stage
        link.hand.withLock { $0.refuses = "preview it again" }
        its.install()
        await its.settled()
        #expect(its.stage == seen && its.problem == "preview it again")
    }

    /// It's read again at the commit you saw, and installed as you left it.
    @Test func aBotDoesLessFromTheStart() async throws {
        let its = await shown()
        #expect(await its.narrow("qa", to: "less") == nil)
        #expect(link.asked.last ==
            #"template.preview {"at":"4f2a","factory":"acme","folder":"web","narrowed":{"qa":"less"},"url":"https://x.test/t.git"}"#)
        guard case .shown(let now) = its.stage else { Issue.record("\(its.stage)"); return }
        #expect(now.bots.first?.narrowedFrom == "all" && now.rules(of: "qa") == "less")
        its.install()
        await its.settled()
        #expect(link.asked.last?.contains(#""narrowed":{"qa":"less"}"#) == true)
    }

    @Test func whatLetsItDoMoreIsntTaken() async {
        let its = await shown()
        let seen = its.stage
        link.hand.withLock { $0.refuses = "only narrowing is taken" }
        #expect(await its.narrow("qa", to: "more") == "only narrowing is taken")
        link.hand.withLock { ($0.refuses, $0.stops) = (nil, ["it doesn't load so"]) }
        #expect(await its.narrow("qa", to: "broken") == "it doesn't load so")
        #expect(its.stage == seen)
    }

    /// A paired phone or Mac installs nothing.
    @Test func overAPhonesLinkThereIsNone() {
        let link = FakeLink()
        #expect(FactoryStore(id: "acme", link: link, clock: .demo()).installing("https://x.test/t.git") == nil)
        #expect(link.asked() == [])
    }
}
