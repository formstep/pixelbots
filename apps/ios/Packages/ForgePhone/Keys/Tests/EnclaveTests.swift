import CryptoKit
import ForgeWire
import Foundation
import Security
import Testing

@testable import ForgePhone

private let studio = Data(repeating: 0xa1, count: 16)
private let message = Data("a handshake".utf8)

/// The simulator's Keychain and Secure Enclave, those of this app alone. What
/// is kept when is tested on the Mac (PairingsTests); here is whether iOS
/// does what that builds on.
///
/// Each test starts and ends with nothing in them.
@Suite(.serialized) final class EnclaveTests {
    private let vault = EnclaveVault()
    private let folder = FileManager.default.temporaryDirectory
        .appending(path: "forge-keys-\(UUID().uuidString)")

    init() throws { try vault.wipe() }

    deinit {
        do { try vault.wipe() } catch { Issue.record("left in the Keychain: \(error)") }
        try? FileManager.default.removeItem(at: folder)
    }

    private func make(_ use: KeyUse) throws -> MadeKey {
        try vault.makeKey(use, tag: use.tag(at: studio))
    }

    private func attributes(_ query: [CFString: Any]) throws -> [CFString: Any] {
        var query = query
        query[kSecReturnAttributes] = true
        var found: CFTypeRef?
        try #require(SecItemCopyMatching(query as CFDictionary, &found) == errSecSuccess)
        return try #require(found as? [CFString: Any])
    }

    /// A key's attributes, and the key.
    private func look(at name: KeyName) throws -> (has: [CFString: Any], key: SecKey) {
        let query: [CFString: Any] = [
            kSecClass: kSecClassKey, kSecAttrApplicationLabel: name.label,
        ]
        var found: CFTypeRef?
        let whole = query.merging([kSecReturnRef: true]) { $1 }
        try #require(SecItemCopyMatching(whole as CFDictionary, &found) == errSecSuccess)
        return (try attributes(query), found as! SecKey)
    }

    @Test func aConnectionKeyIsFoundAgainAndSigns() throws {
        let made = try make(.connection)
        #expect(try vault.keys() == [made.name])
        let again = try #require(try vault.signer(made.name))
        #expect(again.publicKey() == made.signer.publicKey())
        #expect(again.publicKey().count == 91)

        let key = try P256.Signing.PublicKey(derRepresentation: again.publicKey())
        let signature = try P256.Signing.ECDSASignature(
            derRepresentation: try again.sign(message: message))
        #expect(key.isValidSignature(signature, for: message))
        #expect(!key.isValidSignature(signature, for: Data("another".utf8)))
    }

    /// With a key that asks for no face, as the simulator makes no other: the
    /// way an answer is signed finds the key by its name, and signs.
    @Test func anAnswerIsSignedByTheKeyItNamesAndByNoOther() throws {
        let (made, other) = (try make(.connection), try make(.connection))
        let signed = try #require(try vault.signAnswer(message, with: made.name))
        let signature = try P256.Signing.ECDSASignature(derRepresentation: signed)
        for (signer, isIts) in [(made.signer, true), (other.signer, false)] {
            let key = try P256.Signing.PublicKey(derRepresentation: signer.publicKey())
            #expect(key.isValidSignature(signature, for: message) == isIts)
        }
        try vault.delete(made.name)
        #expect(try vault.signAnswer(message, with: made.name) == nil)
    }

    @Test func aKeyIsTheEnclavesAndNeverLeavesIt() throws {
        let (has, key) = try look(at: try make(.connection).name)
        #expect(has[kSecAttrTokenID] as? String == kSecAttrTokenIDSecureEnclave as String)
        #expect(has[kSecAttrSynchronizable] as? Bool != true)
        #expect(SecKeyCopyExternalRepresentation(key, nil) == nil)
    }

    /// The key just made is asked, as iOS tells it only there: neither a key
    /// that's found again nor its item in the Keychain says how it's protected.
    @Test func aConnectionKeyIsForThisPhoneAloneAndOnlyWhileUnlocked() throws {
        let made = try #require(try make(.connection).signer as? EnclaveSigner)
        let has = try #require(SecKeyCopyAttributes(made.key) as? [CFString: Any])
        let access = try #require(has[kSecAttrAccessControl] as CFTypeRef?)
        let asked = try EnclaveVault.access(.connection)
        #expect(CFEqual(access, asked), "it has \(access), and was asked for \(asked)")
        // And so that being equal says something:
        let looser = try #require(
            SecAccessControlCreateWithFlags(
                nil, kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly, .privateKeyUsage, nil))
        #expect(!CFEqual(access, looser))
        #expect(!CFEqual(access, try EnclaveVault.access(.answer)))
    }

    /// The simulator makes no key that asks for a face, whether or not one is
    /// set up. So nothing here shows that an answer key is made as asked, that
    /// it asks for a face, or that it goes with one: only a real iPhone does.
    ///
    /// If this fails because the key was made, a simulator can show more now.
    @Test func theSimulatorMakesNoAnswerKeyAtAll() throws {
        #expect(throws: Self.noFaces) { try make(.answer) }
        #expect(try vault.keys().isEmpty)
    }

    /// "This call is not supported on iOS Simulator."
    private static let noFaces = KeepError.refused(
        -25293, under: "com.apple.LocalAuthentication -1020")
    private static let hasFace = Result { try EnclaveVault().hasBiometry() }

    /// Where a face is set up and the answer key can't be made, the phone
    /// isn't paired with less. Here the simulator's own refusal stops it.
    @Test(.enabled("Face ID isn't enrolled") { try hasFace.get() })
    func withAFaceAndNoAnswerKeyThePairingStopsAndLeavesNothing() async throws {
        let pairings = try Pairings(in: vault, folder: folder)
        await #expect(throws: Self.noFaces) { try await pairings.makeKeys(for: studio) }
        #expect(try vault.keys().isEmpty && vault.item() == nil)
        #expect(try await pairings.current() == nil)
    }

    /// As when you pair again with the same Mac.
    @Test func ofTwoKeysWithOneTagEachIsFoundAndDeletedAlone() throws {
        let (old, new) = (try make(.connection), try make(.connection))
        #expect(old.name.tag == new.name.tag && old.name.label != new.name.label)
        #expect(Set(try vault.keys()) == [old.name, new.name])
        #expect(try vault.signer(old.name)?.publicKey() == old.signer.publicKey())
        #expect(try vault.signer(new.name)?.publicKey() == new.signer.publicKey())
        try vault.delete(new.name)
        #expect(try vault.keys() == [old.name] && vault.signer(new.name) == nil)
        // One that's gone already is no error.
        try vault.delete(new.name)
    }

    @Test func aKeyThatIsntTheEnclavesIsNone() throws {
        let tag = Data(KeyUse.connection.tag(at: studio).utf8)
        let wanted: [CFString: Any] = [
            kSecAttrKeyType: kSecAttrKeyTypeECSECPrimeRandom, kSecAttrKeySizeInBits: 256,
            kSecPrivateKeyAttrs: [kSecAttrIsPermanent: true, kSecAttrApplicationTag: tag]
                as [CFString: Any],
        ]
        let key = try #require(SecKeyCreateRandomKey(wanted as CFDictionary, nil))
        let has = try #require(SecKeyCopyAttributes(key) as? [CFString: Any])
        let label = try #require(has[kSecAttrApplicationLabel] as? Data)
        let name = KeyName(tag: String(decoding: tag, as: UTF8.self), label: label)
        #expect(try vault.keys().isEmpty && vault.signer(name) == nil)

        // Forgetting takes it too.
        try vault.wipe()
        let query: [CFString: Any] = [kSecClass: kSecClassKey]
        #expect(SecItemCopyMatching(query as CFDictionary, nil) == errSecItemNotFound)
    }

    /// Whatever its account, and also one in iCloud.
    private static var anyItem: [CFString: Any] {
        [kSecClass: kSecClassGenericPassword, kSecAttrSynchronizable: kSecAttrSynchronizableAny]
    }

    @Test func theItemIsWrittenReplacedAndDeleted() throws {
        #expect(try vault.item() == nil)
        for item in ["one", "two"] {
            try vault.put(Data(item.utf8))
            #expect(try vault.item() == Data(item.utf8))
            // There's never a second one beside it.
            var found: CFTypeRef?
            let all = Self.anyItem.merging([
                kSecMatchLimit: kSecMatchLimitAll, kSecReturnAttributes: true,
            ]) { $1 }
            try #require(SecItemCopyMatching(all as CFDictionary, &found) == errSecSuccess)
            #expect((found as? [[CFString: Any]])?.count == 1)
        }
        try vault.wipe()
        #expect(try vault.item() == nil)
        #expect(SecItemCopyMatching(Self.anyItem as CFDictionary, nil) == errSecItemNotFound)
        // Nothing there to delete is no error.
        try vault.wipe()
    }

    @Test func theItemIsForThisPhoneAloneAndOnlyWhileUnlocked() throws {
        // Written, and written over.
        for item in ["one", "two"] {
            try vault.put(Data(item.utf8))
            let has = try attributes(Self.anyItem)
            #expect(has[kSecAttrService] as? String == "forge")
            #expect(has[kSecAttrAccount] as? String == "pairing")
            #expect(
                has[kSecAttrAccessible] as? String
                    == kSecAttrAccessibleWhenUnlockedThisDeviceOnly as String)
            #expect(has[kSecAttrSynchronizable] as? Bool != true)
        }
    }

    /// The whole way, as the app goes it on a phone without a face set up: the
    /// only one a simulator can pair.
    @Test(.enabled("Face ID is enrolled") { try !hasFace.get() })
    func aPhoneWithoutAFaceIsPairedStartedAgainAndInstalledAnew() async throws {
        let first = try Pairings(in: vault, folder: folder)
        let keys = try await first.makeKeys(for: studio)
        #expect(keys.answerKey == nil)
        let code = PairingCode(
            relay: "relay.example", place: studio, mac: Data(repeating: 7, count: 32),
            secret: Data(repeating: 5, count: 16), door: Data(repeating: 9, count: 16))
        let door = Secret(String(repeating: "0", count: 32))
        let paired = try Asking.Paired(
            Hello(mac: "studio", paired: Hello.Paired(number: 3, door: door)), by: code)
        let kept = try await first.keep(paired, with: keys, name: "iPhone 18 Pro")

        let next = try Pairings(in: vault, folder: folder)
        #expect(try await next.current() == kept)
        let signer = try await next.signer(for: kept)
        #expect(signer.publicKey() == keys.connection.publicKey())
        #expect(try !signer.sign(message: message).isEmpty)
        #expect(Set(try vault.keys()) == Set(kept.keys))

        // iOS deletes an app's files with it, and keeps its Keychain.
        try FileManager.default.removeItem(at: folder)
        let anew = try Pairings(in: vault, folder: folder)
        #expect(try await anew.current() == nil)
        #expect(try vault.keys().isEmpty && vault.item() == nil)
    }
}
