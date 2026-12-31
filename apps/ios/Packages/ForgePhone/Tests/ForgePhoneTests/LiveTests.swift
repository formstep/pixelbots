import CryptoKit
import ForgeLink
import ForgeWire
import Foundation
import Synchronization
import Testing

@testable import ForgePhone
@testable import ForgeStore

/// The made-up Mac of apps/ios/scripts/live.mjs: a throwaway forged with the
/// fake `claude`, and the relay in workerd.
struct Studio {
    var home, code, bin, relay, pass: String

    static let here: Studio? = {
        let of = { (name: String) in ProcessInfo.processInfo.environment["FORGE_LIVE_\(name)"] }
        guard let home = of("HOME"), let code = of("CODE"), let bin = of("BIN"), let relay = of("RELAY"),
            let pass = of("PASS")
        else { return nil }
        return Studio(home: home, code: code, bin: bin, relay: relay, pass: pass)
    }()

    /// `forge` with these words, on that Mac and never on yours.
    func forge(_ words: String...) throws -> Forge {
        try Forge(
            URL(filePath: bin).appending(path: "forge"), words,
            environment: ["HOME": home, "FORGE_HOME": home, "FORGE_NO_LAUNCHD": "1"])
    }
}

/// A `forge` that runs, and what it's told and says. One task at a time has
/// it.
final class Forge: @unchecked Sendable {
    private let process = Process()
    private let typed = Pipe()
    private let printed = Pipe()
    private let asked = Pipe()

    init(_ program: URL, _ words: [String], environment: [String: String]) throws {
        process.executableURL = program
        process.arguments = words
        process.environment = environment
        (process.standardInput, process.standardOutput) = (typed, printed)
        process.standardError = asked
        try process.run()
    }

    deinit { if process.isRunning { process.terminate() } }

    func type(_ line: String) throws {
        try typed.fileHandleForWriting.write(contentsOf: Data("\(line)\n".utf8))
    }

    func firstLine() async throws -> String {
        for try await line in printed.fileHandleForReading.bytes.lines { return line }
        throw CancellationError()
    }

    /// What it says beside its output, up to and with `end`.
    func says(until end: String) async throws -> String {
        var said: [UInt8] = []
        for try await byte in asked.fileHandleForReading.bytes {
            said.append(byte)
            if said.suffix(end.utf8.count).elementsEqual(end.utf8) { break }
        }
        return String(decoding: said, as: UTF8.self)
    }

    /// Whether it ended well.
    func ended() async throws -> Bool {
        while process.isRunning { try await Task.sleep(for: .milliseconds(20)) }
        return process.terminationStatus == 0
    }
}

/// A pairing on that Mac, up to its question.
private struct Question {
    var mac: Forge
    var key: SoftwareSigner
    var asking: Asking
    var words: String

    /// `first` gets the code before the phone asks with it.
    init(
        at studio: Studio, name: String,
        first: (PairingCode) async throws -> Void = { _ in }
    ) async throws {
        mac = try studio.forge("phone", "pair", "--relay", studio.relay)
        // Once it's kept, it isn't asked for again, and the line would be the
        // answer to the digits.
        let keeps = URL(filePath: studio.home).appending(path: "secrets/phone/relay-pass")
        if !FileManager.default.fileExists(atPath: keeps.path) { try mac.type(studio.pass) }
        let code = try parsePairingCode(text: try await mac.firstLine())
        #expect(code.relay == studio.relay)
        try await first(code)
        key = SoftwareSigner()
        asking = try await Self.ask(with: code, name: name, key)
        words = try await mac.says(until: "[y/N] ")
    }

    /// The code is there a moment before the relay has heard of its door.
    static func ask(
        with code: PairingCode, name: String, _ key: any PhoneSigner
    ) async throws -> Asking {
        while true {
            do {
                return try await Asking.start(
                    with: code, name: name, connection: key,
                    answerKey: SoftwareSigner().publicKey(), client: "forge-ios/test")
            } catch SocketEnd.closed(let why) where [.door, .noMac].contains(why) {
                try await Task.sleep(for: .milliseconds(100))
            }
        }
    }
}

private func next(_ link: LastingLink) async throws -> LinkState {
    for await state in link.states where state != .connecting { return state }
    throw CancellationError()
}

/// Milestone R10's first half (docs/spec-relay.md §12), with the real
/// programs. `apps/ios/scripts/test.sh live` runs it.
@Suite(.serialized, .enabled(if: Studio.here != nil), .timeLimit(.minutes(2)))
struct LiveTests {
    @Test func aPhoneThatsRefusedHearsWhy() async throws {
        let studio = try #require(Studio.here)
        let question = try await Question(at: studio, name: "Another phone")
        try question.mac.type("n")
        await #expect {
            try await question.asking.answer()
        } throws: { error in
            guard case LinkError.refused(let refusal) = error else { return false }
            return refusal.code == RpcError.forbidden && refusal.why == .known(.refused)
        }
    }

    /// Whoever leaves as the handshake is signed: the connection is made, and
    /// still no secret is sent.
    @Test func whoeverLeavesAsItSignsSendsNoSecret() async throws {
        let studio = try #require(Studio.here)
        let question = try await Question(at: studio, name: "Test phone") { code in
            let asking = Task {
                try await Question.ask(with: code, name: "Who left", LeavingSigner())
            }
            await #expect(throws: CancellationError.self) { try await asking.value }
        }
        // The code wasn't used up, and the Mac heard of this phone alone.
        #expect(!question.words.contains("Who left"))
        try question.mac.type("n")
        await #expect(throws: LinkError.self) { try await question.asking.answer() }
    }

    @Test func aPhoneIsPairedReadsAChatAndIsCutOffByItsRemoval() async throws {
        let studio = try #require(Studio.here)
        // A Mac with another key than the code's hears no secret, and the
        // code still pairs afterwards.
        let question = try await Question(at: studio, name: "Test phone") { code in
            var other = code
            other.mac[0] ^= 1
            await #expect(throws: PhoneError.WrongKey) {
                _ = try await Question.ask(with: other, name: "Test phone", SoftwareSigner())
            }
        }
        let digits = question.asking.digits
        #expect(digits.count == 6)
        let shown = "\(digits.prefix(3)) \(digits.suffix(3))"
        #expect(question.words.hasSuffix("Test phone asks to be paired. Does it show \(shown)? [y/N] "))
        try question.mac.type("y")
        let paired = try await question.asking.answer()

        let link = LastingLink(paired.way, signer: question.key, client: "forge-ios/test")
        link.connect()
        guard case .open(let hello) = try await next(link) else {
            Issue.record("it isn't let in")
            return
        }
        #expect(hello.mac == paired.mac && hello.paired == nil)
        #expect(try await question.mac.says(until: ".\n").hasSuffix("Paired as phone \(paired.number).\n"))
        #expect(try await question.mac.ended())

        try await reads(link)
        try await writesOnce(link)
        try await opensALongChat(link, on: studio)

        // The app is left, and opened again straight away.
        link.close()
        link.connect()
        #expect(try await next(link) == .closed(.left))
        guard case .open = try await next(link) else {
            Issue.record("it isn't let in again")
            return
        }

        // One door holds one connection, so this one ends first.
        link.close()
        #expect(try await next(link) == .closed(.left))
        var other = paired.way
        other.mac[0] ^= 1
        let elsewhere = LastingLink(other, signer: question.key, client: "forge-ios/test")
        elsewhere.connect()
        #expect(try await next(elsewhere) == .closed(.wrongMac))

        link.connect()
        guard case .open = try await next(link) else {
            Issue.record("it isn't let in once more")
            return
        }
        #expect(try await studio.forge("phone", "remove", "\(paired.number)").ended())
        #expect(try await next(link) == .closed(.notLetIn))
        await #expect(throws: LinkError.notConnected) {
            try await link.call(.botList, Data("{}".utf8))
        }
        try await isPairedAgain(on: studio)
    }

    /// As "Pair again" does it, with a new code.
    private func isPairedAgain(on studio: Studio) async throws {
        let question = try await Question(at: studio, name: "Test phone")
        try question.mac.type("y")
        let paired = try await question.asking.answer()
        let link = LastingLink(paired.way, signer: question.key, client: "forge-ios/test")
        link.connect()
        guard case .open(let hello) = try await next(link) else {
            Issue.record("it isn't let in with a new pairing")
            return
        }
        #expect(hello.mac == paired.mac)
        #expect(try await question.mac.ended())

        // The last phone is removed while its app isn't open. The Mac's place
        // at the relay went with it, so nobody is there to say "door", and it
        // looks like a Mac that sleeps.
        link.close()
        #expect(try await next(link) == .closed(.left))
        #expect(try await studio.forge("phone", "remove", "\(paired.number)").ended())
        link.connect()
        #expect(try await next(link) == .closed(.macAway))
        link.close()
    }

    #if os(macOS)
        /// As the Mac app does it: this Mac's Enclave, files of its own, and
        /// the other Mac read by what's kept there, also after a restart.
        @Test(.enabled(if: SecureEnclave.isAvailable))
        func anotherMacPairsIsReadAndForgets() async throws {
            let studio = try #require(Studio.here)
            let mac = try studio.forge("phone", "pair", "--relay", studio.relay)
            let keeps = URL(filePath: studio.home).appending(path: "secrets/phone/relay-pass")
            if !FileManager.default.fileExists(atPath: keeps.path) { try mac.type(studio.pass) }
            let text = try await mac.firstLine() + "\n"
            let folder = FileManager.default.temporaryDirectory
                .appending(path: "forge-live-\(UUID().uuidString)", directoryHint: .isDirectory)
            defer { try? FileManager.default.removeItem(at: folder) }
            // Without the key for answers: while the screen is locked, as at
            // night, none that needs Touch ID can be made.
            let open: @Sendable () async throws -> Pairings = {
                try Pairings(
                    in: SealedVault(folder: folder, isBiometrySetUp: { false }), folder: folder)
            }
            let keeper = PhoneKeeper(client: "forge-mac/test", open: open) {
                Pairer($0, name: "Laptop", client: "forge-mac/test")
            }
            #expect(try await keeper.current() == nil)
            #expect(keeper.reading(of: text) == .code)
            var tries = 0
            while true {
                do {
                    try await keeper.pair(with: text) { digits in
                        let shown = "\(digits.prefix(3)) \(digits.suffix(3))"
                        let asks = try? await mac.says(until: "[y/N] ")
                        #expect(
                            asks?.hasSuffix("Laptop asks to be paired. Does it show \(shown)? [y/N] ")
                                == true)
                        try? mac.type("y")
                    }
                    break
                } catch PairingEnd.ranOut where tries < 50 {
                    // The relay hears of a code's door a moment after it's shown.
                    tries += 1
                    try await Task.sleep(for: .milliseconds(100))
                }
            }

            let kept = try #require(try await keeper.current())
            let link = try #require(kept.link as? LastingLink)
            link.connect()
            guard case .open(let hello) = try await next(link) else {
                Issue.record("this Mac isn't let in")
                return
            }
            #expect(hello.mac == kept.name)
            #expect(try await mac.ended())
            try await reads(link)
            try await writesOnce(link)
            link.close()

            // The app is quit and opened again.
            let again = PhoneKeeper(client: "forge-mac/test", open: open) {
                Pairer($0, name: "Laptop", client: "forge-mac/test")
            }
            let later = try #require(try await again.current())
            #expect(later.number == kept.number)
            let second = try #require(later.link as? LastingLink)
            second.connect()
            guard case .open = try await next(second) else {
                Issue.record("this Mac isn't let in again")
                return
            }
            second.close()
            #expect(try await next(second) == .closed(.left))
            try await writesAndAnswersAMention(over: second, in: folder)
            try await again.forget()
            #expect(try await again.current() == nil)
            #expect(try await studio.forge("phone", "remove", "\(kept.number)").ended())
        }
    #endif

    /// Both sides as the Mac app has them: one lets the other in over its
    /// forged's socket, sees it in its list, and shuts it out again.
    @MainActor
    @Test func theMacAppLetsAnotherIn() async throws {
        let studio = try #require(Studio.here)
        let socket = URL(filePath: studio.home).appending(path: "forged.sock").path
        let session = Session(
            link: LocalLink(socket: socket, client: "forge-mac/test", mac: "studio"), clock: .phone)
        session.start()
        defer { session.end() }
        while session.shown == nil { try await Task.sleep(for: .milliseconds(20)) }
        let store = try #require(session.shown)
        let door = try #require(store.openDoor())
        door.open(relay: studio.relay, pass: studio.pass)
        var code: String?
        while code == nil {
            if case .shows(let shown) = door.stage { code = shown }
            if case .failed(let why) = door.stage { Issue.record("\(why)"); return }
            try await Task.sleep(for: .milliseconds(20))
        }
        let text = try #require(code)

        let folder = FileManager.default.temporaryDirectory
            .appending(path: "forge-live-\(UUID().uuidString)", directoryHint: .isDirectory)
        defer { try? FileManager.default.removeItem(at: folder) }
        let keeper = PhoneKeeper(
            client: "forge-mac/test", open: { try Pairings(in: FakeVault(), folder: folder) }
        ) { Pairer($0, name: "Laptop", client: "forge-mac/test") }
        let digits = Mutex("")
        for left in (0..<50).reversed() {
            do {
                try await keeper.pair(with: text) { shown in
                    digits.withLock { $0 = shown }
                    while true {
                        if case .asks(let asks) = await door.stage {
                            #expect(asks.name == "Laptop" && asks.digits == shown)
                            break
                        }
                        try? await Task.sleep(for: .milliseconds(20))
                    }
                    await door.answer(true)
                }
                break
            } catch PairingEnd.ranOut where left > 0 {
                // The relay hears of a code's door a moment after it's shown.
                try await Task.sleep(for: .milliseconds(100))
            }
        }
        let kept = try #require(try await keeper.current())
        kept.link.connect()
        let link = try #require(kept.link as? LastingLink)
        guard case .open = try await next(link) else {
            Issue.record("it isn't let in")
            return
        }
        await door.settled()
        #expect(door.stage == .paired(PairAsks(name: "Laptop", digits: digits.withLock(\.self))))

        store.show([.phones])
        while store.shelf.phones.value == nil { try await Task.sleep(for: .milliseconds(20)) }
        let its = try #require(store.shelf.phones.value?.phones.first { $0.number == kept.number })
        #expect(its.name == "Laptop" && its.isHere)
        #expect(await store.remove(phone: kept.number) == nil)
        #expect(try await next(link) == .closed(.notLetIn))
    }

    /// As the app does it: from a pasted text to a connection by what's kept.
    @Test func aPastedCodePairsAndIsKept() async throws {
        let studio = try #require(Studio.here)
        let mac = try studio.forge("phone", "pair", "--relay", studio.relay)
        let keeps = URL(filePath: studio.home).appending(path: "secrets/phone/relay-pass")
        if !FileManager.default.fileExists(atPath: keeps.path) { try mac.type(studio.pass) }
        guard case .code(let code) = PastedCode(try await mac.firstLine() + "\n") else {
            Issue.record("the code isn't read")
            return
        }
        let folder = FileManager.default.temporaryDirectory
            .appending(path: "forge-live-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: folder) }
        let pairings = try Pairings(in: FakeVault(), folder: folder)
        let pairer = Pairer(pairings, name: "Pasted phone", client: "forge-ios/test")
        let pairing = try await Self.pair(pairer, with: code) { digits in
            let shown = "\(digits.prefix(3)) \(digits.suffix(3))"
            let asks = try? await mac.says(until: "[y/N] ")
            #expect(asks?.hasSuffix("Pasted phone asks to be paired. Does it show \(shown)? [y/N] ") == true)
            try? mac.type("y")
        }
        #expect(try await pairings.current() == pairing)
        let link = LastingLink(
            pairing.way, signer: try await pairings.signer(for: pairing), client: "forge-ios/test")
        link.connect()
        guard case .open(let hello) = try await next(link) else {
            Issue.record("it isn't let in")
            return
        }
        #expect(hello.mac == pairing.mac)
        #expect(try await mac.ended())
        link.close()
    }

    /// The code is there a moment before the relay has heard of its door,
    /// which a person who copies it never sees.
    private static func pair(
        _ pairer: Pairer, with code: PairingCode, show: @Sendable (String) async -> Void
    ) async throws -> Pairing {
        for _ in 0..<100 {
            do {
                return try await pairer.pair(with: code, show: show)
            } catch PairingEnd.ranOut {
                try await Task.sleep(for: .milliseconds(100))
            }
        }
        throw PairingEnd.ranOut
    }

    /// What the app's screens ask for, read by the app's own types.
    private func reads(_ link: LastingLink) async throws {
        let factories: [FactorySummary] = try await link.call(.factoryList, NoParams())
        let factory = try #require(factories.first?.id)
        let history = HistoryParams(factory: factory, channel: "all", limit: 50)
        let said: [MessageInfo] = try await link.call(.channelHistory, history)
        // Another test may have written after them.
        #expect(said.prefix(2).map(\.author) == ["you", "developer"])
        #expect(said.first?.text == "@developer hi")

        let its = FactoryParams(factory: factory)
        let bots: [BotInfo] = try await link.call(.botList, its)
        #expect(bots.contains { $0.id == "developer" })
        let projects: [ProjectInfo] = try await link.call(.projectList, its)
        let main = try #require(projects.first(where: \.main)?.name)
        let runs: [RunSummary] = try await link.call(.runList, RunsParams(factory: factory, limit: 50))
        let run = try #require(runs.first?.number)
        let _: RunDetail = try await link.call(.runGet, RunParams(factory: factory, run: run))
        let _: [ApprovalInfo] = try await link.call(
            .approvalList, ApprovalsParams(factory: factory, limit: 50))
        let _: [BoardSummary] = try await link.call(.boardList, its)
        let _: BoardInfo = try await link.call(
            .boardShow, BoardParams(factory: factory, project: main))
        let _: RoutineList = try await link.call(.routineList, its)
        let _: UsageSummary = try await link.call(.usageSummary, its)
        let _: MacSettings = try await link.call(.settingsGet, NoParams())

        // What happened before is sent again, as events.
        let subscribed: SubscribeResult = try await link.call(
            .subscribe, SubscribeParams(factory: factory, sinceSeq: 0, deltas: false))
        var newest = 0
        for await note in link.notes {
            guard case .event(let event) = note else { continue }
            #expect(event.seq > newest && event.factory == factory)
            newest = event.seq
            if event.kind == "run.completed" { break }
        }
        #expect(newest <= subscribed.lastSeq)
    }

    /// A message goes once, however often it's sent, and never without the id
    /// that says which it is (docs/spec-relay.md §5.5).
    private func writesOnce(_ link: LastingLink) async throws {
        let factories: [FactorySummary] = try await link.call(.factoryList, NoParams())
        let factory = try #require(factories.first?.id)
        let id = UUID()
        let words = "Sent twice as \(id.uuidString)"
        let post = try Wire.encode(PostParams(factory: factory, channel: "all", text: words, requestId: id))
        let first = try await link.call(.channelPost, post)
        #expect(try await link.call(.channelPost, post) == first)
        let history = HistoryParams(factory: factory, channel: "all", limit: 50)
        let said: [MessageInfo] = try await link.call(.channelHistory, history)
        #expect(said.filter { $0.text == words }.count == 1)

        // One to a bot starts it, and its answer comes back.
        let asks = PostParams(
            factory: factory, channel: "all", text: "@developer hi \(id.uuidString)", requestId: UUID())
        let posted: PostResult = try await link.call(.channelPost, asks)
        let run = try #require(posted.runs.first)
        #expect(run.bot == "developer")
        var answer: MessageInfo?
        for _ in 0..<200 where answer == nil {
            try await Task.sleep(for: .milliseconds(50))
            let now: [MessageInfo] = try await link.call(.channelHistory, history)
            answer = now.first { $0.runId == run.id && $0.author == "developer" }
        }
        #expect(answer?.text.isEmpty == false)

        let nameless = PostParams(factory: factory, channel: "all", text: words)
        await refused("a phone's write needs a request_id") {
            try await link.call(.channelPost, try Wire.encode(nameless))
        }
        let other = PostParams(factory: factory, channel: "all", text: "Another", requestId: id)
        await refused("this request_id was used for another request") {
            try await link.call(.channelPost, try Wire.encode(other))
        }
    }

    /// As the app has it, with its stores: what's written is on disk until
    /// the Mac has it, and the mention that comes back is dismissed.
    @MainActor
    private func writesAndAnswersAMention(over link: LastingLink, in folder: URL) async throws {
        let kept = folder.appending(path: "kept", directoryHint: .isDirectory)
        try FileManager.default.createDirectory(at: kept, withIntermediateDirectories: true)
        let files = {
            FileManager.default.enumerator(at: kept, includingPropertiesForKeys: nil)?
                .compactMap { ($0 as? URL)?.pathExtension == "json" ? $0 : nil }.count
        }
        let session = Session(link: link, clock: .phone, in: kept)
        session.start()
        while session.shown?.asks.value == nil { try await Task.sleep(for: .milliseconds(20)) }
        let store = try #require(session.shown)
        store.show([.asks])

        let sending = Task { await store.send("@developer say hi to @you", to: .lead) }
        guard case .posted = await sending.value else {
            Issue.record("it isn't posted")
            return
        }
        #expect(files() == 0, "the Mac has it")
        let mention = { store.asks.value?.first { if case .mention = $0.ask { true } else { false } } }
        for _ in 0..<500 where mention() == nil { try await Task.sleep(for: .milliseconds(20)) }
        let ask = try #require(mention())
        await store.answers.give(.deny, to: ask, in: store)
        #expect(store.answers.taken == 1 && store.answers.standing(of: ask.id, in: store) == .init())
        #expect(store.asks.value?.contains { $0.id == ask.id } == false)

        // The app is left with a message on its way: it waits for the Mac.
        let last = Task { await store.send("@you a note", to: .lead) }
        while store.chat(.lead).outgoing.first?.firstSent == nil { await Task.yield() }
        #expect(files() == 1, "on disk before it's sent")
        session.leave()
        guard case .posted = await last.value else {
            Issue.record("the last one isn't posted")
            return
        }
        #expect(files() == 0)
        await session.hasLeft()
    }

    /// A chat whose newest page is longer than a phone gets in an answer, as
    /// the app's store reads it. Notes on a card start no bot.
    private func opensALongChat(_ link: LastingLink, on studio: Studio) async throws {
        #expect(try await studio.forge("card", "create", "Long words").ended())
        let factories: [FactorySummary] = try await link.call(.factoryList, NoParams())
        let factory = try #require(factories.first?.id)
        let boards: [BoardSummary] = try await link.call(
            .boardList, FactoryParams(factory: factory))
        let card = try #require(boards.flatMap(\.numbers).max())
        let long = String(repeating: "\u{6F22}", count: 90_000)
        for at in 1...24 {
            let _: PostResult = try await link.call(
                .channelPost,
                PostParams(factory: factory, channel: "#\(card)", text: "\(at) \(long)", requestId: UUID()))
        }
        let whole = HistoryParams(factory: factory, channel: "#\(card)", limit: 50)
        await #expect { let _: [MessageInfo] = try await link.call(.channelHistory, whole) } throws: { error in
            guard case LinkError.refused(let refusal) = error else { return false }
            return refusal.isTooLong
        }

        let store = await FactoryStore(id: factory, link: link, clock: .phone)
        let chat = await store.chat(.card(card))
        await store.loadChat(.card(card))
        let newest = await chat.messages.compactMap { Int($0.text.prefix { $0 != " " }) }
        #expect(newest.last == 24 && newest.count < 24)
        while await chat.hasOlder {
            guard case .read = await store.readOlder(in: .card(card), once: {}) else { break }
        }
        let all = await chat.messages.compactMap { Int($0.text.prefix { $0 != " " }) }
        #expect(all == Array(1...24), "\(all)")
    }

    private func refused(_ words: String, _ call: () async throws -> Data) async {
        await #expect { try await call() } throws: { error in
            guard case LinkError.refused(let refusal) = error else { return false }
            return refusal.message == words
        }
    }
}
