import ForgeLink
import ForgeWire
import Foundation
import LocalAuthentication
import Synchronization
import Testing

@testable import ForgePhone

private let code = PairingCode(
    relay: "relay.example", place: Data(repeating: 0xa1, count: 16),
    mac: Data(repeating: 7, count: 32), secret: Data(repeating: 5, count: 16),
    door: Data(repeating: 9, count: 16))

private func paired(door: Character = "0") throws -> Asking.Paired {
    let door = Secret(String(repeating: door, count: 32))
    return try Asking.Paired(
        Hello(mac: "studio", paired: Hello.Paired(number: 3, door: door)), by: code)
}

private func forbidden(_ why: Word<RpcError.Unpaired>?, code: Int = 7) -> LinkError {
    .refused(RpcError(code: code, message: "forged's words", why: why))
}

/// A phone that pairs with a Mac in a test's hands.
private final class Phone: Sendable {
    let vault = FakeVault()
    let pairings: Pairings
    /// The digits it showed.
    let shown = Mutex<[String]>([])
    let asked = Mutex<[String]>([])
    let cancels = Mutex(0)
    private let folder = FileManager.default.temporaryDirectory
        .appending(path: "forge-pairer-\(UUID().uuidString)")

    init() throws { pairings = try Pairings(in: vault, folder: folder) }
    deinit { try? FileManager.default.removeItem(at: folder) }

    var keys: Int { vault.state.withLock(\.keys.count) }
    var isPaired: Bool { vault.state.withLock { $0.item != nil } }

    /// `start` is what comes before the digits, `answer` what the Mac says
    /// then.
    func pair(
        start: @escaping @Sendable () async throws -> Void = {},
        answer: @escaping @Sendable () async throws -> Asking.Paired
    ) async throws(PairingEnd) -> Pairing {
        let pairer = Pairer(pairings, name: "iPhone 18 Pro") { [self] _, name, _ in
            asked.withLock { $0.append(name) }
            try await start()
            return Pairer.Asked(digits: "123456", answer: answer) { [self] in
                cancels.withLock { $0 += 1 }
            }
        }
        return try await pairer.pair(with: code) { [self] digits in
            shown.withLock { $0.append(digits) }
        }
    }
}

private let hour = Duration.seconds(3_600)

@Suite(.timeLimit(.minutes(1))) struct PairerTests {
    @Test func aConfirmedPairingIsKept() async throws {
        let phone = try Phone()
        let pairing = try await phone.pair { try paired() }
        #expect(pairing.mac == "studio" && pairing.number == 3 && pairing.name == "iPhone 18 Pro")
        #expect(try await phone.pairings.current() == pairing)
        #expect(phone.keys == 2 && phone.shown.withLock(\.self) == ["123456"])
        #expect(phone.asked.withLock(\.self) == ["iPhone 18 Pro"])
        _ = try await phone.pairings.signer(for: pairing)
    }

    /// Every case refused, before the digits are there and after. None keeps
    /// a key, and none a pairing.
    static let refusals: [(any Error & Sendable, PairingEnd)] = [
        (forbidden(.known(.badCode)), .badCode),
        (forbidden(.known(.refused)), .refused),
        (forbidden(.known(.notConfirmed)), .notConfirmed),
        (forbidden(nil), .said("forged's words")),
        (forbidden(.other("too_late")), .said("forged's words")),
        // A `why` of another error isn't the pairing's.
        (forbidden(.known(.refused), code: 3), .said("forged's words")),
        (
            LinkError.refused(RpcError(code: 1, message: "old", update: .known(.app))),
            .update(.app, words: "old")
        ),
        (
            LinkError.refused(RpcError(code: 1, message: "old", update: .known(.mac))),
            .update(.mac, words: "old")
        ),
        (LinkError.refused(RpcError(code: 1, message: "old")), .update(.mac, words: "old")),
        (PhoneError.WrongKey, .wrongMac),
        (SocketEnd.closed(.door), .ranOut), (SocketEnd.closed(.noMac), .ranOut),
        (SocketEnd.closed(.closed), .ranOut), (SocketEnd.closed(.again), .ranOut),
        (PhoneError.Closed, .ranOut), (LinkError.notConnected, .ranOut),
        (SocketEnd.unreachable, .relayAway("relay.example")),
        (SocketEnd.noRelay, .relayAway("relay.example")),
        (SocketEnd.lost, .relayAway("relay.example")),
        (SocketEnd.nonsense, .relayAway("relay.example")),
        (SocketEnd.closed(.relay), .relayAway("relay.example")),
        (SocketEnd.refused(.relay), .relayAway("relay.example")),
        (SocketEnd.offline, .offline),
        (SocketEnd.closed(.tooMany), .tooMany), (SocketEnd.refused(.slowDown), .tooMany),
        (LinkError.unreadable, .unreadable), (PhoneError.Handshake("x"), .unreadable),
        (PhoneError.Signing, .notKept),
    ]

    @Test func whateverIsRefusedPairsNobody() async throws {
        for (error, end) in Self.refusals {
            for isEarly in [true, false] {
                let phone = try Phone()
                await #expect(throws: end, "\(error)") {
                    try await phone.pair(start: { if isEarly { throw error } }) { throw error }
                }
                #expect(phone.keys == 0 && !phone.isPaired, "\(error)")
                #expect(phone.shown.withLock(\.count) == (isEarly ? 0 : 1), "\(error)")
            }
        }
    }

    /// Before the digits the Mac is silent; after them nobody confirmed, and
    /// the code has run out.
    @Test func aMacThatSaysNothingIsToldApart() async throws {
        let phone = try Phone()
        await #expect(throws: PairingEnd.noAnswer) {
            try await phone.pair(start: { throw LinkError.noAnswer }) { try paired() }
        }
        await #expect(throws: PairingEnd.ranOut) {
            try await phone.pair { throw LinkError.noAnswer }
        }
        #expect(phone.keys == 0 && !phone.isPaired)
    }

    @Test func aPairingThatFailsLeavesTheOneBefore() async throws {
        let phone = try Phone()
        let before = try await phone.pair { try paired() }
        await #expect(throws: PairingEnd.refused) {
            try await phone.pair { throw forbidden(.known(.refused)) }
        }
        #expect(try await phone.pairings.current() == before)
        #expect(phone.keys == 2)
        _ = try await phone.pairings.signer(for: before)
    }

    // MARK: Leaving

    @Test func whoeverLeavesIsntPaired() async throws {
        for isEarly in [true, false] {
            let phone = try Phone()
            let (waits, wait) = AsyncStream<Void>.makeStream()
            let pairing = Task {
                try await phone.pair(start: {
                    guard isEarly else { return }
                    wait.yield()
                    try await Task.sleep(for: hour)
                }) {
                    wait.yield()
                    try await Task.sleep(for: hour)
                    return try paired()
                }
            }
            for await _ in waits { break }
            pairing.cancel()
            await #expect(throws: PairingEnd.left) { try await pairing.value }
            #expect(phone.keys == 0 && !phone.isPaired)
            if !isEarly {
                for _ in 0..<500 where phone.cancels.withLock(\.self) == 0 {
                    try await Task.sleep(for: .milliseconds(10))
                }
                #expect(phone.cancels.withLock(\.self) == 1, "the Mac is told")
            }
        }
    }

    /// The Mac's yes comes in as you leave.
    @Test func aYesThatComesTooLateIsNone() async throws {
        let phone = try Phone()
        let pairing = Task {
            try await phone.pair {
                try? await Task.sleep(for: hour)
                return try paired()
            }
        }
        for _ in 0..<500 where phone.shown.withLock(\.isEmpty) {
            try await Task.sleep(for: .milliseconds(10))
        }
        pairing.cancel()
        await #expect(throws: PairingEnd.left) { try await pairing.value }
        #expect(phone.keys == 0 && !phone.isPaired)
    }

    /// The real one, at a relay that says nothing: it leaves at once, and not
    /// when its time is over.
    @Test func leavingEndsTheConnection() async throws {
        let relay = try await TextRelay(nil)
        var there = code
        there.relay = relay.address
        let asking = Task { [there] in
            try await Asking.start(
                with: there, name: "x", connection: SoftwareSigner(), answerKey: nil,
                client: "forge-ios/test", patience: Self.patient)
        }
        try await Task.sleep(for: .milliseconds(200))
        asking.cancel()
        await #expect(throws: (any Error).self) { try await asking.value }
        #expect(await relay.wasLeft())
    }

    private static let patient: Patience = {
        var patience = Patience()
        patience.handshake = hour
        return patience
    }()

    // MARK: What iOS refuses

    @Test(arguments: [FakeVault.Step.makeAnswerKey, .biometry])
    func withoutItsKeysNothingIsAsked(step: FakeVault.Step) async throws {
        let phone = try Phone()
        phone.vault.state.withLock { $0.refuses = [step] }
        await #expect(throws: PairingEnd.notKept) { try await phone.pair { try paired() } }
        #expect(phone.asked.withLock(\.isEmpty) && phone.keys == 0)
    }

    @Test func faceIDTurnedOffForTheAppIsSaid() async throws {
        let phone = try Phone()
        phone.vault.state.withLock { $0.isBiometryOff = true }
        await #expect(throws: PairingEnd.faceIDOff) { try await phone.pair { try paired() } }
        #expect(phone.asked.withLock(\.isEmpty) && phone.keys == 0)
    }

    @Test func aPairingThatCantBeWrittenIsNone() async throws {
        let phone = try Phone()
        phone.vault.state.withLock { $0.refuses = [.put] }
        await #expect(throws: PairingEnd.notKept) { try await phone.pair { try paired() } }
        #expect(phone.keys == 0 && !phone.isPaired)
    }
}

@Test func aPhoneIsCalledByItsModel() {
    #expect(PhoneModel.name(of: "iPhone19,2") == "iPhone 18 Pro")
    #expect(PhoneModel.name(of: "iPhone16,1") == "iPhone 15 Pro")
    #expect(PhoneModel.name(of: "iPhone99,1") == "iPhone")
}
