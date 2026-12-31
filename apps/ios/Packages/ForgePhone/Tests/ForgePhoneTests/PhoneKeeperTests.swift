import ForgeLink
import ForgeWire
import Foundation
import Synchronization
import Testing

@testable import ForgePhone

/// A code as a Mac shows one, from forge-phone's own vectors.
private func aCode() throws -> String {
    let root = (0..<7).reduce(URL(filePath: #filePath)) { url, _ in url.deletingLastPathComponent() }
    let file = root.appending(path: "crates/forge-phone/tests/vectors.json")
    let vectors = try JSONSerialization.jsonObject(with: Data(contentsOf: file)) as? [String: Any]
    let codes = try #require(vectors?["codes"] as? [[String: Any]])
    return try #require(codes.first?["text"] as? String)
}

/// A phone as the screens know it, with a Mac that always says yes.
private final class Phone: Sendable {
    let vault = FakeVault()
    /// How often its keys were opened, and whether iOS refuses to.
    let opens = Mutex(0)
    let isShut = Mutex(false)
    let asked = Mutex(0)
    private let folder = FileManager.default.temporaryDirectory
        .appending(path: "forge-keeper-\(UUID().uuidString)")

    deinit { try? FileManager.default.removeItem(at: folder) }

    var keeper: PhoneKeeper {
        PhoneKeeper(client: "forge-ios/test") { [self] in
            opens.withLock { $0 += 1 }
            // Long enough for another to ask meanwhile.
            try await Task.sleep(for: .milliseconds(20))
            if isShut.withLock(\.self) { throw FakeVault.locked }
            return try Pairings(in: vault, folder: folder)
        } pairer: { [self] pairings in
            Pairer(pairings, name: "iPhone 18 Pro") { [self] code, _, _ in
                asked.withLock { $0 += 1 }
                return Pairer.Asked(digits: "482913") {
                    let door = Secret(String(repeating: "0", count: 32))
                    return try Asking.Paired(
                        Hello(mac: "studio", paired: Hello.Paired(number: 3, door: door)), by: code)
                } cancel: {
                }
            }
        }
    }

    func refuses(_ steps: FakeVault.Step...) { vault.state.withLock { $0.refuses = Set(steps) } }
    var keys: Int { vault.state.withLock(\.keys.count) }
    var item: Data? { vault.state.withLock(\.item) }
}

@Suite(.timeLimit(.minutes(1))) struct PhoneKeeperTests {
    private struct Unexpected: Error {}
    private let phone = Phone()

    @Test func aPastedCodeMakesItsMacTheCurrentOne() async throws {
        let keeper = phone.keeper
        #expect(try await keeper.current() == nil)
        let shown = Mutex<[String]>([])
        try await keeper.pair(with: try aCode()) { digits in shown.withLock { $0.append(digits) } }
        #expect(shown.withLock(\.self) == ["482913"])
        let mac = try #require(try await keeper.current())
        #expect(mac.name == "studio" && mac.number == 3)
        let kept = try #require(mac.folder, "what waits for this Mac needs a place")
        #expect(FileManager.default.fileExists(atPath: kept.path))
        // Until I9 it brings a mention's answer, and none that lets a bot do
        // something.
        guard case .mentions = mac.link.answerMeans else { throw Unexpected() }
        #expect(phone.opens.withLock(\.self) == 1, "a second start deletes a try's keys")
        try await keeper.forget()
        #expect(try await keeper.current() == nil)
        #expect(phone.keys == 0 && phone.item == nil)
        #expect(!FileManager.default.fileExists(atPath: kept.path), "forgotten with what waited for it")
    }

    @Test func onlyACodePairs() async throws {
        let code = try aCode()
        let keeper = phone.keeper
        #expect(keeper.reading(of: code) == .code)
        #expect(keeper.reading(of: "FORGE2:ABC") == .newer)
        #expect(keeper.reading(of: "forge phone pair") == .none)
        for text in ["", "forge phone pair", "FORGE2:ABC", String(code.dropLast(4))] {
            await #expect(throws: PairingEnd.badCode) { try await keeper.pair(with: text) { _ in } }
        }
        #expect(phone.asked.withLock(\.self) == 0 && phone.keys == 0)
    }

    @Test func keysThatDontOpenAreTriedAgainAndNoPairingIsLost() async throws {
        let keeper = phone.keeper
        phone.isShut.withLock { $0 = true }
        await #expect(throws: KeysEnd.closed) { try await keeper.current() }
        await #expect(throws: PairingEnd.notKept) {
            try await keeper.pair(with: try! aCode()) { _ in }
        }
        await #expect(throws: (any Error).self) { try await keeper.forget() }
        #expect(phone.asked.withLock(\.self) == 0)
        phone.isShut.withLock { $0 = false }
        phone.opens.withLock { $0 = 0 }
        async let first = keeper.current()
        async let second = keeper.current()
        _ = try await (first, second)
        #expect(phone.opens.withLock(\.self) == 1)
    }

    /// Each leaves what's there as it is, and none says there's no pairing.
    @Test func aPairingThatIsntReadIsToldApart() async throws {
        let keeper = phone.keeper
        try await keeper.pair(with: try aCode()) { _ in }
        let (item, keys) = (phone.item, phone.keys)

        phone.refuses(.item)
        await #expect(throws: KeysEnd.closed) { try await keeper.current() }
        phone.refuses()
        phone.vault.state.withLock { $0.item = Data("{\"version\": 2}".utf8) }
        await #expect(throws: KeysEnd.unreadable) { try await keeper.current() }
        #expect(phone.keys == keys)

        phone.vault.state.withLock { ($0.item, $0.keys) = (item, [:]) }
        await #expect(throws: KeysEnd.unreadable) { try await keeper.current() }
        #expect(phone.item == item)
    }

    @Test func aMacThatCouldntBeForgottenIsStillThere() async throws {
        let keeper = phone.keeper
        try await keeper.pair(with: try aCode()) { _ in }
        phone.refuses(.remove)
        await #expect(throws: (any Error).self) { try await keeper.forget() }
        #expect(phone.item != nil)
    }
}
