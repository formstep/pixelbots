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
    var item: Data? { vault.state.withLock(\.item) }

    /// Changes the pairing that's kept into one this app can't read.
    func spoilThePairing(_ spoil: (inout [String: Any]) -> Void) throws {
        let kept = try #require(item)
        var fields = try #require(try JSONSerialization.jsonObject(with: kept) as? [String: Any])
        spoil(&fields)
        let spoiled = try JSONSerialization.data(withJSONObject: fields)
        vault.state.withLock { $0.item = spoiled }
    }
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
        func isSetUp(_ code: LAError.Code, kind: LABiometryType = .faceID) throws -> Bool {
            let why = NSError(domain: LAErrorDomain, code: code.rawValue)
            return try Biometry.isSetUp(can: false, why, kind: kind)
        }
        #expect(try Biometry.isSetUp(can: true, nil, kind: .faceID))
        #expect(try isSetUp(.biometryLockout))
        #expect(try !isSetUp(.biometryNotEnrolled))
        #expect(try !isSetUp(.passcodeNotSet))
        #expect(try !isSetUp(.biometryNotAvailable, kind: .none))
        // Turned off for this app in Settings, which isn't having none.
        for kind in [LABiometryType.faceID, .touchID] {
            #expect(throws: (any Error).self) { try isSetUp(.biometryNotAvailable, kind: kind) }
        }
        #expect(throws: (any Error).self) { try isSetUp(.notInteractive) }
        #expect(throws: (any Error).self) { try Biometry.isSetUp(can: false, nil, kind: .none) }
        // The same number of somebody else's.
        let other = NSError(domain: "other", code: LAError.biometryNotEnrolled.rawValue)
        #expect(throws: (any Error).self) { try Biometry.isSetUp(can: false, other, kind: .none) }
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
        #expect(phone.item == nil)
    }

    /// It deletes the keys of the try, which is then no pairing to keep.
    @Test(arguments: [studio, laptop])
    func aSecondStartDuringATryLeavesThePairingBefore(place: Data) async throws {
        let first = try phone.start()
        let before = try await pair(first, studio)
        let keys = try await first.makeKeys(for: place)
        let second = try phone.start()
        await #expect(throws: KeepError.otherKeys) {
            try await first.keep(try paired(place, door: "1"), with: keys, name: "")
        }
        try await first.drop(keys)
        for pairings in [first, second] {
            #expect(try await pairings.current() == before)
            _ = try await pairings.signer(for: before)
        }
        #expect(phone.keys == Set(before.keys))
    }

    /// Also where only the key for answers is gone.
    @Test func aPairingIsntKeptWithOneOfItsKeysGone() async throws {
        let pairings = try phone.start()
        let keys = try await pairings.makeKeys(for: studio)
        let answers = try #require(keys.madeForAnswers)
        try phone.vault.delete(answers.name)
        await #expect(throws: KeepError.otherKeys) {
            try await pairings.keep(try paired(studio), with: keys, name: "")
        }
        #expect(phone.item == nil)
    }

    @Test func keysForOneMacArentKeptForAnother() async throws {
        let pairings = try phone.start()
        let keys = try await pairings.makeKeys(for: studio)
        await #expect(throws: KeepError.otherKeys) {
            try await pairings.keep(try paired(laptop), with: keys, name: "")
        }
        #expect(phone.item == nil)
    }

    // MARK: One pairing after another

    @Test(arguments: [studio, laptop])
    func aNewPairingDeletesTheOneBefore(place: Data) async throws {
        let pairings = try phone.start()
        try await pair(pairings, studio)
        let new = try await pair(pairings, place, door: "1")
        #expect(phone.keys == Set(new.keys))
        #expect(try await phone.start().current() == new)
    }

    /// Also the same Mac's: it knows the phone by another number now, and
    /// would do what waited a second time.
    @Test(arguments: [studio, laptop])
    func whatWaitedForAPairingGoesWithIt(place: Data) async throws {
        let pairings = try phone.start()
        let old = await pairings.folder(of: try await pair(pairings, studio))
        try Data("a message".utf8).write(to: old.appending(path: "outbox"))
        let new = await pairings.folder(of: try await pair(pairings, place, door: "1"))
        #expect(new != old && !FileManager.default.fileExists(atPath: old.path))
        #expect(try FileManager.default.contentsOfDirectory(atPath: new.path).isEmpty)
        // What the session before still writes doesn't come to the new one.
        #expect(throws: (any Error).self) {
            try Data("late".utf8).write(to: old.appending(path: "outbox"))
        }
    }

    @Test func aStartKeepsWhatWaits() async throws {
        let pairing = try await pair(try phone.start(), studio)
        let waits = await (try phone.start()).folder(of: pairing).appending(path: "outbox")
        try Data("a message".utf8).write(to: waits)
        #expect(await (try phone.start()).folder(of: pairing) == waits.deletingLastPathComponent())
        #expect(FileManager.default.fileExists(atPath: waits.path))
    }

    @Test func keysOfThePairingBeforeThatCantBeDeletedGoAtTheNextStart() async throws {
        let pairings = try phone.start()
        try await pair(pairings, studio)
        phone.refuses(.delete)
        let new = try await pair(pairings, laptop)
        #expect(phone.keys.count == 4)
        phone.refuses()
        #expect(try await phone.start().current() == new)
        #expect(phone.keys == Set(new.keys))
    }

    /// Whenever the app is killed, the next start has the old pairing or the
    /// new one, with its key, and nothing of the other.
    @Test(arguments: [studio, laptop])
    func anAppThatsKilledLeavesOneWholePairing(place: Data) async throws {
        var ends: Set<String> = []
        for lives in 0..<12 {
            let phone = Phone()
            let pairings = try phone.start()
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
            #expect(phone.keys == Set(current.keys), "\(lives)")
            ends.insert(isNew ? "new" : "old")
        }
        #expect(ends == ["new", "old"])
    }

    /// The same where the pairing before can't be read: it stays as it is with
    /// its keys, or the new one is there and can be read.
    @Test(arguments: [studio, laptop])
    func anAppThatsKilledLeavesTheUnreadablePairingOrTheNewOne(place: Data) async throws {
        var ends: Set<String> = []
        for lives in 0..<12 {
            let phone = Phone()
            let before = try await pair(try phone.start(), studio)
            try phone.spoilThePairing { $0["version"] = 2 }
            let spoiled = phone.item
            let pairings = try phone.start()
            phone.vault.state.withLock { $0.lives = lives }
            let new = try? await pair(pairings, place, door: "1")
            phone.vault.state.withLock { $0.lives = nil }

            let next = try phone.start()
            if phone.item == spoiled {
                #expect(new == nil, "\(lives)")
                await #expect(throws: KeepError.unreadable) { try await next.current() }
                #expect(phone.keys.isSuperset(of: before.keys), "\(lives)")
                ends.insert("old")
            } else {
                let current = try #require(try await next.current())
                #expect(current.way.door == Secret(String(repeating: "1", count: 32)))
                #expect(new == nil || current == new)
                #expect(phone.keys == Set(current.keys), "\(lives)")
                ends.insert("new")
            }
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
        #expect(phone.keys == Set(kept.keys) && phone.item != nil)
        phone.refuses()
        #expect(try await pairings.current() == kept)
    }

    /// Should iOS say that there's no pairing, and not that it's locked.
    @Test func aStartThatIsShownNoPairingDeletesNoKey() async throws {
        let kept = try await pair(try phone.start(), studio)
        phone.vault.state.withLock { $0.hidesItem = true }
        let pairings = try phone.start()
        #expect(phone.keys == Set(kept.keys))
        phone.vault.state.withLock { $0.hidesItem = false }
        #expect(try await pairings.current() == kept)
    }

    /// Items that another version of the app wrote, or that are broken.
    private static let unreadable: [(String, @Sendable (inout [String: Any]) -> Void)] = [
        ("another version", { $0["version"] = 2 }),
        ("no door", { $0["door"] = nil }),
        ("a door that is none", { $0["door"] = "x" }),
        ("a short place", { $0["place"] = studio.dropLast().base64EncodedString() }),
        ("a short hash", { $0["macKey"] = Data(repeating: 7, count: 31).base64EncodedString() }),
        ("no relay's address", { $0["relay"] = "relay.example/elsewhere" }),
    ]

    @Test func aPairingItCantReadIsSaidAndStays() async throws {
        for (what, spoil) in Self.unreadable {
            let phone = Phone()
            let kept = try await pair(try phone.start(), studio)
            try phone.spoilThePairing(spoil)
            let spoiled = phone.item

            let pairings = try phone.start()
            await #expect(throws: KeepError.unreadable, "\(what)") { try await pairings.current() }
            // A try beside it deletes nothing of it either.
            try await pairings.drop(try await pairings.makeKeys(for: laptop))
            #expect(phone.item == spoiled, "\(what)")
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
        #expect(phone.item == nil && phone.keys.isEmpty)
        #expect(try await pairings.current() == nil)
        await #expect(throws: KeepError.otherKeys) {
            try await pairings.keep(try paired(laptop), with: halfway, name: "")
        }
    }

    @Test(arguments: [FakeVault.Step.remove, .delete])
    func whatCantBeForgottenIsAnError(step: FakeVault.Step) async throws {
        let pairings = try phone.start()
        let folder = await pairings.folder(of: try await pair(pairings, studio))
        phone.refuses(step)
        await #expect(throws: FakeVault.locked) { try await pairings.forget() }
        // Where it's still paired, what you write next is kept.
        let isPaired = try await pairings.current() != nil
        #expect(FileManager.default.fileExists(atPath: folder.path) == isPaired)
        phone.refuses()
        try await pairings.forget()
        #expect(phone.item == nil && phone.keys.isEmpty)
    }

    /// Without its pairing nobody would look for them again.
    @Test func filesThatCantBeForgottenKeepThePairing() async throws {
        let pairings = try phone.start()
        let pairing = try await pair(pairings, studio)
        let waits = await pairings.folder(of: pairing).appending(path: "outbox")
        try Data("a message".utf8).write(to: waits)
        let files = FileManager.default
        try files.setAttributes([.posixPermissions: 0o500], ofItemAtPath: phone.folder.path)
        await #expect(throws: (any Error).self) { try await pairings.forget() }
        try files.setAttributes([.posixPermissions: 0o700], ofItemAtPath: phone.folder.path)
        #expect(try await pairings.current() == pairing && phone.keys == Set(pairing.keys))
        try await pairings.forget()
        #expect(phone.item == nil && !files.fileExists(atPath: waits.path))
    }

    @Test func aNewInstallStartsClean() async throws {
        try await pair(try phone.start(), studio)
        try phone.deleteTheApp()
        #expect(try await phone.start().current() == nil)
        #expect(phone.item == nil && phone.keys.isEmpty)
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
        #expect(phone.item == nil && phone.keys.isEmpty)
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
        #expect(phone.item != nil && phone.keys == Set(kept.keys))
        try files.setAttributes([.posixPermissions: 0o700], ofItemAtPath: phone.folder.path)
        #expect(try await phone.start().current() == kept)
    }

    @Test func theMarkIsInNoBackup() throws {
        _ = try phone.start()
        let values = try phone.folder.resourceValues(forKeys: [.isExcludedFromBackupKey])
        #expect(values.isExcludedFromBackup == true)
    }
}
