import CryptoKit
import ForgeLink
import ForgeWire
import Foundation
import LocalAuthentication
import Testing

@testable import ForgePhone

/// Signing your answers with the key a phone was paired with
/// (docs/spec-ios.md §6.8, §9.1). That iOS asks for a face each time, and what
/// it says once one was added, only a real iPhone shows.
@Suite struct AnswerKeyTests {
    private static let place = Data(repeating: 0xa1, count: 16)
    private static let mac = Data(repeating: 7, count: 32)
    private let vault = FakeVault()
    private let folder = FileManager.default.temporaryDirectory
        .appending(path: "forge-answers-\(UUID().uuidString)")

    private func start() throws -> Pairings { try Pairings(in: vault, folder: folder) }

    private func pair(_ pairings: Pairings) async throws -> Pairing {
        let code = PairingCode(
            relay: "relay.example", place: Self.place, mac: Self.mac,
            secret: Data(repeating: 5, count: 16), door: Data(repeating: 9, count: 16))
        let door = Secret(String(repeating: "0", count: 32))
        let keys = try await pairings.makeKeys(for: Self.place)
        return try await pairings.keep(
            try Asking.Paired(Hello(mac: "studio", paired: .init(number: 3, door: door)), by: code),
            with: keys, name: "iPhone 18 Pro")
    }

    private func key(_ pairings: Pairings, _ pairing: Pairing) async throws -> any AnswerKey {
        guard case .signed(let key) = await pairings.answerMeans(of: pairing) else {
            throw KeepError.noKey
        }
        return key
    }

    private static func toSign(
        ask: Int = 812, _ answer: AnswerParams.Answer = .once,
        shown: String = String(repeating: "3f", count: 32)
    ) -> ToSign {
        ToSign(factory: "acme", ask: ask, answer: answer, shown: shown, requestId: UUID())
    }

    private func refuse(_ why: NotSigned?, faces: String = "yours") {
        vault.state.withLock { ($0.notSigned, $0.faces) = (why, Data(faces.utf8)) }
    }

    @Test(arguments: AnswerParams.Answer.allCases)
    func anAnswerIsSignedForThisMacByThePairingsOwnKey(answer: AnswerParams.Answer) async throws {
        defer { try? FileManager.default.removeItem(at: folder) }
        let pairings = try start()
        let pairing = try await pair(pairings)
        let its = Self.toSign(answer)
        let signature = try await key(pairings, pairing).sign(its)

        let name = try #require(pairing.answerKey)
        let signer = try #require(try vault.signer(name))
        let mine = try P256.Signing.PublicKey(derRepresentation: signer.publicKey())
        let der = try P256.Signing.ECDSASignature(derRepresentation: signature)
        let bytes = try answerMessage(
            mac: Self.mac, factory: "acme", approval: 812, answer: answer == .once ? .once : .deny,
            shown: Data(repeating: 0x3f, count: 32), requestId: its.requestId.uuidString)
        #expect(mine.isValidSignature(der, for: bytes))
        // Neither the connection's key, nor another answer.
        let other = try #require(try vault.signer(pairing.connectionKey))
        let theirs = try P256.Signing.PublicKey(derRepresentation: other.publicKey())
        #expect(!theirs.isValidSignature(der, for: bytes))
        let opposite = ToSign(
            factory: "acme", ask: 812, answer: answer == .once ? .deny : .once, shown: its.shown,
            requestId: its.requestId)
        let others = try #require(PairingsKey.message(opposite, to: Self.mac))
        #expect(!mine.isValidSignature(der, for: others))
    }

    /// Nothing is asked of Face ID for it.
    @Test func whatNoMacSendsIsNotSigned() async throws {
        defer { try? FileManager.default.removeItem(at: folder) }
        let pairings = try start()
        let key = try await key(pairings, try await pair(pairings))
        for its in [
            Self.toSign(ask: -1), Self.toSign(shown: ""), Self.toSign(shown: "3f"),
            Self.toSign(shown: String(repeating: "3F", count: 32)),
            Self.toSign(shown: String(repeating: "zz", count: 32)),
        ] {
            await #expect(throws: SigningEnd.failed, "\(its)") { try await key.sign(its) }
        }
    }

    /// Whatever keeps a key from signing that may sign the next time isn't
    /// taken for its end, also if the faces look like others, as they may
    /// with a new version of iOS.
    @Test(arguments: [
        (NotSigned.cancelled, "yours", SigningEnd.cancelled),
        (.cancelled, "others", .cancelled),
        (.notYou, "yours", .cancelled),
        (.notNow, "yours", .failed),
        (.notNow, "others", .failed),
        (.refused(.refused(-25293)), "yours", .failed),
    ])
    func aKeyThatMaySignAgainStays(why: NotSigned, faces: String, end: SigningEnd) async throws {
        defer { try? FileManager.default.removeItem(at: folder) }
        let pairings = try start()
        let pairing = try await pair(pairings)
        let key = try await key(pairings, pairing)
        refuse(why, faces: faces)
        await #expect(throws: end) { try await key.sign(Self.toSign()) }
        #expect(try await pairings.current() == pairing)
        refuse(nil)
        _ = try await key.sign(Self.toSign())
    }

    /// iOS refuses it, and the faces are others than it was made for.
    @Test(arguments: [NotSigned.notYou, .refused(.refused(-25293))])
    func aKeyThatsOfNoUseIsGoneForGood(why: NotSigned) async throws {
        defer { try? FileManager.default.removeItem(at: folder) }
        let pairings = try start()
        let pairing = try await pair(pairings)
        let key = try await key(pairings, pairing)
        refuse(why, faces: "yours and another")
        await #expect(throws: SigningEnd.gone) { try await key.sign(Self.toSign()) }
        try await isGone(pairing)
    }

    @Test func aKeyThatIsntFoundIsGoneForGood() async throws {
        defer { try? FileManager.default.removeItem(at: folder) }
        let pairings = try start()
        let pairing = try await pair(pairings)
        let key = try await key(pairings, pairing)
        try vault.delete(try #require(pairing.answerKey))
        await #expect(throws: SigningEnd.gone) { try await key.sign(Self.toSign()) }
        try await isGone(pairing)
    }

    /// Also at the next start. The phone stays paired, and connects.
    private func isGone(_ before: Pairing) async throws {
        let pairings = try start()
        let now = try #require(try await pairings.current())
        #expect(now.isAnswerKeyGone && !now.hasAnswerKey)
        #expect(now.way == before.way && now.number == before.number)
        guard case .keyGone = await pairings.answerMeans(of: now) else {
            Issue.record("it's still offered")
            return
        }
        _ = try await pairings.signer(for: now)
        #expect(try vault.keys() == [now.connectionKey])
    }

    /// The old Mac's answer ends once another was paired.
    @Test func aKeyThatsGoneChangesNoOtherPairing() async throws {
        defer { try? FileManager.default.removeItem(at: folder) }
        let pairings = try start()
        let old = try await key(pairings, try await pair(pairings))
        let new = try await pair(pairings)
        await #expect(throws: SigningEnd.gone) { try await old.sign(Self.toSign()) }
        #expect(try await pairings.current() == new && new.hasAnswerKey)
    }

    /// If it can't be written, the next answer finds out again.
    @Test func aKeyThatsGoneIsGoneAlsoWhereThatCantBeKept() async throws {
        defer { try? FileManager.default.removeItem(at: folder) }
        let pairings = try start()
        let pairing = try await pair(pairings)
        let key = try await key(pairings, pairing)
        refuse(.notYou, faces: "others")
        vault.state.withLock { $0.refuses = [.put] }
        await #expect(throws: SigningEnd.gone) { try await key.sign(Self.toSign()) }
        #expect(try await pairings.current() == pairing)
        #expect(try vault.keys().count == 2)
    }

    @Test func aPhoneWithoutFaceIDSignsNothing() async throws {
        defer { try? FileManager.default.removeItem(at: folder) }
        vault.state.withLock { $0.hasBiometry = false }
        let pairings = try start()
        let pairing = try await pair(pairings)
        #expect(!pairing.hasAnswerKey && !pairing.isAnswerKeyGone && pairing.faces == nil)
        guard case .unsigned = await pairings.answerMeans(of: pairing) else {
            Issue.record("it has no key")
            return
        }
    }

    /// What a pairing kept by the app before this one says.
    @Test func aPairingFromBeforeIsReadAndItsKeySigns() async throws {
        defer { try? FileManager.default.removeItem(at: folder) }
        let pairings = try start()
        let pairing = try await pair(pairings)
        let item = try #require(try vault.item())
        var fields = try #require(try JSONSerialization.jsonObject(with: item) as? [String: Any])
        #expect(fields.removeValue(forKey: "faces") != nil && fields["isAnswerKeyGone"] == nil)
        try vault.put(try JSONSerialization.data(withJSONObject: fields))
        let read = try #require(try await pairings.current())
        #expect(read.answerKey == pairing.answerKey && read.faces == nil)
        let key = try await key(pairings, read)
        _ = try await key.sign(Self.toSign())
        // Without a word of the faces it was made for, only a missing key is
        // known to be gone.
        refuse(.notYou, faces: "others")
        await #expect(throws: SigningEnd.cancelled) { try await key.sign(Self.toSign()) }
        #expect(try await pairings.current() == read)
    }

    @Test func whyIsReadFromWhatIOSWraps() {
        func error(_ domain: String, _ code: Int, _ under: NSError? = nil) -> NSError {
            NSError(domain: domain, code: code, userInfo: under.map { [NSUnderlyingErrorKey: $0] } ?? [:])
        }
        let status = NSOSStatusErrorDomain
        func face(_ code: LAError.Code) -> NSError { error(LAErrorDomain, code.rawValue) }
        for code in [LAError.Code.userCancel, .systemCancel, .appCancel, .userFallback] {
            #expect(NotSigned(face(code)) == .cancelled)
            #expect(NotSigned(error(status, -25293, face(code))) == .cancelled)
        }
        #expect(NotSigned(error(status, Int(errSecUserCanceled))) == .cancelled)
        #expect(NotSigned(face(.authenticationFailed)) == .notYou)
        #expect(NotSigned(face(.biometryLockout)) == .notNow)
        #expect(NotSigned(face(.notInteractive)) == .notNow)
        #expect(NotSigned(error(status, -25308)) == .notNow)
        #expect(NotSigned(KeepError.refused(-25308)) == .notNow)
        #expect(NotSigned(KeepError.noKey) == .refused(.noKey))
        // The same numbers of somebody else's say nothing.
        #expect(NotSigned(error("other", -2)) == .refused(.refused(-2)))
        #expect(NotSigned(error(status, -25293)) == .refused(.refused(-25293)))
    }
}
