import ForgeWire
import Foundation
import LocalAuthentication
import Testing

@testable import ForgePhone

private let studio = Data(repeating: 0xa1, count: 16)
private let laptop = Data(repeating: 0xb2, count: 16)

private func paired(_ place: Data, door: Character = "0") throws -> Asking.Paired {
    let code = PairingCode(
        relay: "relay.example", place: place, mac: Data(repeating: 7, count: 32),
        secret: Data(repeating: 5, count: 16), door: Data(repeating: 9, count: 16))
    let door = Secret(String(repeating: door, count: 32))
    return try Asking.Paired(
        Hello(mac: "studio", paired: Hello.Paired(number: 3, door: door)), by: code)
}

/// A phone: what outlives the app, and the app's files.
private final class Phone {
    let vault = FakeVault()
    let folder = FileManager.default.temporaryDirectory
        .appending(path: "forge-pairings-\(UUID().uuidString)")

    deinit { try? FileManager.default.removeItem(at: folder) }

    func start() throws -> Pairings { try Pairings(in: vault, folder: folder) }
    func deleteTheApp() throws { try FileManager.default.removeItem(at: folder) }
    func refuses(_ steps: FakeVault.Step...) { vault.state.withLock { $0.refuses = Set(steps) } }

    var keys: Set<KeyName> { vault.state.withLock { Set($0.keys.keys) } }
    var items: [String: Data] { vault.state.withLock(\.items) }
}

@discardableResult
private func pair(_ pairings: Pairings, _ place: Data, door: Character = "0") async throws -> Pairing {
    let keys = try await pairings.makeKeys(for: place)
    return try await pairings.keep(
        try paired(place, door: door), with: keys, name: "iPhone 18 Pro",
        day: Date(timeIntervalSince1970: 1_800_000_000))
}

@Suite struct PairingsTests {
    private let phone = Phone()

    @Test func aPairingIsThereAgainAtTheNextStart() async throws {
        let first = try phone.start()
        #expect(try await first.current() == nil)
        let keys = try await first.makeKeys(for: studio)
        let kept = try await first.keep(try paired(studio), with: keys, name: "iPhone 18 Pro")

        let next = try phone.start()
        let current = try #require(try await next.current())
        #expect(current == kept)
        #expect(current.way == (try paired(studio)).way && current.number == 3)
        #expect(current.mac == "studio" && current.name == "iPhone 18 Pro" && current.hasAnswerKey)
        #expect(
            try await next.signer(for: current).publicKey() == keys.connection.publicKey())
        #expect(phone.keys == Set(keys.names) && keys.names.count == 2)
    }

    @Test func aPairingShowsItsDoorToNobody() async throws {
        let pairing = try await pair(try phone.start(), studio, door: "d")
        var shown = "\(pairing) \(String(reflecting: pairing))"
        dump(pairing, to: &shown)
        #expect(!shown.contains("dddd"))
    }

    // MARK: A phone without Face ID

    @Test func withoutFaceIDThereIsNoAnswerKeyAndThePairingSaysSo() async throws {
        phone.vault.state.withLock { $0.hasBiometry = false }
        let pairings = try phone.start()
        #expect(try await pairings.makeKeys(for: studio).answerKey == nil)
        #expect(try await !pair(pairings, studio).hasAnswerKey)
        #expect(phone.keys.count == 1)
    }

    /// It isn't paired with less than it can have, and leaves no key.
    @Test(arguments: [FakeVault.Step.makeAnswerKey, .biometry])
    func anAnswerKeyThatCantBeMadeStopsThePairing(step: FakeVault.Step) async throws {
        let pairings = try phone.start()
        phone.refuses(step)
        await #expect(throws: FakeVault.locked) { try await pairings.makeKeys(for: studio) }
        #expect(phone.keys.isEmpty)
    }

    @Test func onlyAPhoneThatHasNoneGoesWithoutFaceID() throws {
        func isSetUp(_ code: LAError.Code) throws -> Bool {
            try Biometry.isSetUp(can: false, NSError(domain: LAErrorDomain, code: code.rawValue))
        }
        #expect(try Biometry.isSetUp(can: true, nil))
        #expect(try isSetUp(.biometryLockout))
        for none in [LAError.biometryNotEnrolled, .biometryNotAvailable, .passcodeNotSet] {
            #expect(try !isSetUp(none))
        }
        #expect(throws: (any Error).self) { try isSetUp(.notInteractive) }
        #expect(throws: (any Error).self) { try Biometry.isSetUp(can: false, nil) }
        // The same number of somebody else's.
        let other = NSError(domain: "other", code: LAError.biometryNotEnrolled.rawValue)
        #expect(throws: (any Error).self) { try Biometry.isSetUp(can: false, other) }
    }

    // MARK: A pairing that doesn't come through

    /// Also with the same Mac, whose keys have the same tags.
    @Test(arguments: [studio, laptop])
    func aPairingThatFailsLeavesTheOneBefore(place: Data) async throws {
        let pairings = try phone.start()
        let before = try await pair(pairings, studio)
        let keys = try await pairings.makeKeys(for: place)
        #expect(phone.keys.count == 4)
        try await pairings.drop(keys)
        #expect(phone.keys == Set(before.keys))
        #expect(try await pairings.current() == before)
        await #expect(throws: KeepError.otherKeys) {
            try await pairings.keep(try paired(place), with: keys, name: "")
        }
    }

    @Test func aPairingThatCantBeWrittenLeavesTheOneBefore() async throws {
        let pairings = try phone.start()
        let before = try await pair(pairings, studio)
        let keys = try await pairings.makeKeys(for: studio)
        phone.refuses(.put)
        await #expect(throws: FakeVault.locked) {
            try await pairings.keep(try paired(studio, door: "1"), with: keys, name: "")
        }
        #expect(try await pairings.current() == before)
        try await pairings.drop(keys)
        #expect(phone.keys == Set(before.keys))
    }

    @Test func keysThatCantBeDeletedAreAnErrorAndGoNextTime() async throws {
        let pairings = try phone.start()
        let keys = try await pairings.makeKeys(for: studio)
        phone.refuses(.delete)
        await #expect(throws: FakeVault.locked) { try await pairings.drop(keys) }
        phone.refuses()
        try await pairings.drop(keys)
        #expect(phone.keys.isEmpty)
    }

    /// You cancel while the Mac's yes comes in.
    @Test func aLateCancelDeletesNoKeyThatsKept() async throws {
        let pairings = try phone.start()
        let keys = try await pairings.makeKeys(for: studio)
        let kept = try await pairings.keep(try paired(studio), with: keys, name: "")
        try await pairings.drop(keys)
        #expect(phone.keys == Set(kept.keys))
    }

    /// An earlier try ends late: it neither keeps nor deletes the newer one's.
    @Test func onlyTheNewestTryCounts() async throws {
        let pairings = try phone.start()
        let old = try await pairings.makeKeys(for: studio)
        let new = try await pairings.makeKeys(for: studio)
        #expect(phone.keys == Set(new.names))
        try await pairings.drop(old)
        #expect(phone.keys == Set(new.names))
        await #expect(throws: KeepError.otherKeys) {
            try await pairings.keep(try paired(studio), with: old, name: "")
        }
        #expect(phone.items.isEmpty)
    }

    @Test func keysForOneMacArentKeptForAnother() async throws {
        let pairings = try phone.start()
        let keys = try await pairings.makeKeys(for: studio)
        await #expect(throws: KeepError.otherKeys) {
            try await pairings.keep(try paired(laptop), with: keys, name: "")
        }
        #expect(phone.items.isEmpty)
    }

    // MARK: One pairing after another

    @Test(arguments: [studio, laptop])
    func aNewPairingDeletesTheOneBefore(place: Data) async throws {
        let pairings = try phone.start()
        try await pair(pairings, studio)
        let new = try await pair(pairings, place, door: "1")
        #expect(phone.items.keys.elementsEqual([new.account]))
        #expect(phone.keys == Set(new.keys))
        #expect(try await phone.start().current() == new)
    }

    /// Whenever the app is killed, the next start has the old pairing or the
    /// new one, with its key, and nothing of the other.
    @Test(arguments: [studio, laptop])
    func anAppThatsKilledLeavesOneWholePairing(place: Data) async throws {
        var ends: Set<String> = []
        for lives in 0..<12 {
            let phone = Phone()
            let pairings = try phone.start()
            // So that the older one's order isn't the lowest there is.
            try await pair(pairings, laptop)
            let before = try await pair(pairings, studio)
            phone.vault.state.withLock { $0.lives = lives }
            let new = try? await pair(pairings, place, door: "1")
            phone.vault.state.withLock { $0.lives = nil }

            let next = try phone.start()
            let current = try #require(try await next.current())
            let isNew = current.way.door == Secret(String(repeating: "1", count: 32))
            #expect(isNew || current == before)
            // Once it was said to be kept, it is.
            #expect(new == nil || current == new)
            #expect(phone.items.count == 1 && phone.keys == Set(current.keys), "\(lives)")
            ends.insert(isNew ? "new" : "old")
        }
        #expect(ends == ["new", "old"])
    }

    @Test func keysOfAFirstTryThatWasKilledGoWithTheNext() async throws {
        _ = try await phone.start().makeKeys(for: studio)
        let kept = try await pair(try phone.start(), laptop)
        #expect(phone.keys == Set(kept.keys))
    }

    // MARK: What can't be read

    @Test func aLockedPhoneIsNoPhoneWithoutAPairing() async throws {
        let kept = try await pair(try phone.start(), studio)
        phone.refuses(.item)
        let pairings = try phone.start()
        await #expect(throws: FakeVault.locked) { try await pairings.current() }
        #expect(phone.keys == Set(kept.keys) && phone.items.count == 1)
        phone.refuses()
        #expect(try await pairings.current() == kept)
    }

    /// Items that another version of the app wrote, or that are broken.
    private static let unreadable: [(String, @Sendable (inout [String: Any]) -> Void)] = [
        ("another version", { $0["version"] = 2 }),
        ("no door", { $0["door"] = nil }),
        ("a door that is none", { $0["door"] = "x" }),
        ("another place than its account's", { $0["place"] = laptop.base64EncodedString() }),
        ("a short hash", { $0["macKey"] = Data(repeating: 7, count: 31).base64EncodedString() }),
        ("no relay's address", { $0["relay"] = "relay.example/elsewhere" }),
    ]

    @Test func aPairingItCantReadIsSaidAndStays() async throws {
        for (what, spoil) in Self.unreadable {
            let phone = Phone()
            let kept = try await pair(try phone.start(), studio)
            var item = try #require(
                try JSONSerialization.jsonObject(with: kept.item()) as? [String: Any])
            spoil(&item)
            let spoiled = try JSONSerialization.data(withJSONObject: item)
            phone.vault.state.withLock { $0.items[kept.account] = spoiled }

            let pairings = try phone.start()
            await #expect(throws: KeepError.unreadable, "\(what)") { try await pairings.current() }
            // A try beside it deletes nothing of it either.
            try await pairings.drop(try await pairings.makeKeys(for: laptop))
            #expect(phone.items == [kept.account: spoiled], "\(what)")
            #expect(phone.keys == Set(kept.keys), "\(what)")

            let new = try await pair(pairings, laptop)
            #expect(try await pairings.current() == new, "\(what)")
            #expect(phone.keys == Set(new.keys), "\(what)")
        }
    }

    @Test func aPairingWithoutItsKeySaysSo() async throws {
        let pairings = try phone.start()
        let kept = try await pair(pairings, studio)
        phone.vault.state.withLock { $0.keys = [:] }
        await #expect(throws: KeepError.noKey) { try await pairings.signer(for: kept) }
    }

    /// Their words could say anything, so they aren't kept.
    @Test func aRefusalNamesTheErrorsUnderItWithoutTheirWords() {
        func error(_ domain: String, _ code: Int, under: NSError? = nil) -> NSError {
            var info: [String: Any] = [NSLocalizedDescriptionKey: "words"]
            info[NSUnderlyingErrorKey] = under
            return NSError(domain: domain, code: code, userInfo: info)
        }
        #expect(KeepError(refusal: error("top", -25293)) == .refused(-25293))
        let two = error("top", -25293, under: error("middle", -1020, under: error("last", 3)))
        #expect(KeepError(refusal: two) == .refused(-25293, under: "middle -1020, last 3"))
    }

    // MARK: Forgetting, and a new install

    @Test func forgettingLeavesNothing() async throws {
        let pairings = try phone.start()
        try await pair(pairings, studio)
        let halfway = try await pairings.makeKeys(for: laptop)
        try await pairings.forget()
        #expect(phone.items.isEmpty && phone.keys.isEmpty)
        #expect(try await pairings.current() == nil)
        await #expect(throws: KeepError.otherKeys) {
            try await pairings.keep(try paired(laptop), with: halfway, name: "")
        }
    }

    @Test(arguments: [FakeVault.Step.remove, .delete])
    func whatCantBeForgottenIsAnError(step: FakeVault.Step) async throws {
        let pairings = try phone.start()
        try await pair(pairings, studio)
        phone.refuses(step)
        await #expect(throws: FakeVault.locked) { try await pairings.forget() }
        phone.refuses()
        try await pairings.forget()
        #expect(phone.items.isEmpty && phone.keys.isEmpty)
    }

    @Test func aNewInstallStartsClean() async throws {
        try await pair(try phone.start(), studio)
        try phone.deleteTheApp()
        #expect(try await phone.start().current() == nil)
        #expect(phone.items.isEmpty && phone.keys.isEmpty)
    }

    /// Nobody gets to an old pairing, and the next start tries again.
    @Test(arguments: [FakeVault.Step.remove, .delete])
    func aNewInstallThatCantDeleteDoesntStart(step: FakeVault.Step) async throws {
        try await pair(try phone.start(), studio)
        try phone.deleteTheApp()
        phone.refuses(step)
        for _ in 0..<2 { #expect(throws: FakeVault.locked) { try phone.start() } }
        phone.refuses()
        #expect(try await phone.start().current() == nil)
        #expect(phone.items.isEmpty && phone.keys.isEmpty)
    }

    /// Else the next start would delete a pairing made after this one.
    @Test func aStartThatCantBeMarkedIsNone() async throws {
        try Data().write(to: phone.folder)
        #expect(throws: (any Error).self) { try phone.start() }
    }

    @Test func aStartThatCantTellDeletesNothing() async throws {
        let kept = try await pair(try phone.start(), studio)
        let files = FileManager.default
        try files.setAttributes([.posixPermissions: 0], ofItemAtPath: phone.folder.path)
        #expect(throws: (any Error).self) { try phone.start() }
        #expect(phone.items.count == 1 && phone.keys == Set(kept.keys))
        try files.setAttributes([.posixPermissions: 0o700], ofItemAtPath: phone.folder.path)
        #expect(try await phone.start().current() == kept)
    }

    @Test func theMarkIsInNoBackup() throws {
        _ = try phone.start()
        let values = try phone.folder.resourceValues(forKeys: [.isExcludedFromBackupKey])
        #expect(values.isExcludedFromBackup == true)
    }
}
