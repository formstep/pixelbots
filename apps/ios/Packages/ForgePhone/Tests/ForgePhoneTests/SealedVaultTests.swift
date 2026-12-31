#if os(macOS)
import CryptoKit
import ForgeLink
import ForgeWire
import Foundation
import Testing

@testable import ForgePhone

/// The Mac app's keys, in this Mac's Enclave and a temporary folder. Nothing
/// of it is in a Keychain.
@Suite(.enabled(if: SecureEnclave.isAvailable, "this Mac has no Secure Enclave"))
struct SealedVaultTests {
    private final class Folder {
        let url = FileManager.default.temporaryDirectory
            .appending(path: "forge-sealed-\(UUID().uuidString)", directoryHint: .isDirectory)
        deinit { try? FileManager.default.removeItem(at: url) }

        var files: [String] {
            ((try? FileManager.default.contentsOfDirectory(atPath: url.path)) ?? []).sorted()
        }
        var vault: SealedVault { SealedVault(folder: url, isBiometrySetUp: { false }) }
    }

    private let place = Data(repeating: 7, count: 16)

    private let door = String(repeating: "ab", count: 16)

    private func paired(at place: Data, mac: String = "Studio") throws -> Asking.Paired {
        let code = PairingCode(
            relay: "relay.example", place: place, mac: Data(repeating: 3, count: 32),
            secret: Data(repeating: 5, count: 16), door: Data(repeating: 9, count: 16))
        return try Asking.Paired(
            Hello(mac: mac, paired: Hello.Paired(number: 2, door: Secret(door))), by: code)
    }

    @Test func aKeySignsAlsoAfterTheAppWasQuit() throws {
        let folder = Folder()
        let made = try folder.vault.makeKey(.connection, tag: KeyUse.connection.tag(at: place))
        #expect(try folder.vault.keys() == [made.name])
        let signer = try #require(try folder.vault.signer(made.name))
        #expect(signer.publicKey() == made.signer.publicKey())
        let key = try P256.Signing.PublicKey(derRepresentation: signer.publicKey())
        let signature = try P256.Signing.ECDSASignature(
            derRepresentation: try signer.sign(message: Data("hello".utf8)))
        #expect(key.isValidSignature(signature, for: Data("hello".utf8)))
    }

    @Test func thePairingIsKeptSealedAndForItsOwnerAlone() async throws {
        let folder = Folder()
        let pairings = try Pairings(in: folder.vault, folder: folder.url)
        let keys = try await pairings.makeKeys(for: place)
        #expect(keys.answerKey == nil)
        let kept = try await pairings.keep(try paired(at: place), with: keys, name: "Laptop")

        let again = try Pairings(in: folder.vault, folder: folder.url)
        #expect(try await again.current() == kept)
        _ = try await again.signer(for: kept)
        for name in folder.files where name != "installed" {
            let file = folder.url.appending(path: name)
            let mode = try FileManager.default.attributesOfItem(atPath: file.path)[.posixPermissions]
            #expect(mode as? Int == 0o600, "\(name)")
            let data = try Data(contentsOf: file)
            for secret in [door, "relay.example", "Studio"] {
                #expect(data.range(of: Data(secret.utf8)) == nil, "\(name) has \(secret)")
            }
        }
        let its = try FileManager.default.attributesOfItem(atPath: folder.url.path)
        #expect(its[.posixPermissions] as? Int == 0o700)
    }

    @Test func aChangedPairingIsRefusedAndNotTakenForNone() throws {
        let folder = Folder()
        try folder.vault.put(Data("a pairing".utf8))
        #expect(try folder.vault.item() == Data("a pairing".utf8))
        let file = folder.url.appending(path: "pairing")
        var data = try Data(contentsOf: file)
        data[data.count - 40] ^= 1
        try data.write(to: file)
        #expect(throws: KeepError.unreadable) { try folder.vault.item() }
        try Data("no pairing at all".utf8).write(to: file)
        #expect(throws: KeepError.unreadable) { try folder.vault.item() }
        // Its key is gone, and the pairing isn't.
        try folder.vault.put(Data("a pairing".utf8))
        try FileManager.default.removeItem(at: folder.url.appending(path: "seal"))
        #expect(throws: KeepError.unreadable) { try folder.vault.item() }
    }

    /// Another Mac's, or another folder's, opens nothing here.
    @Test func aPairingIsOpenedByItsOwnKeyAlone() throws {
        let (mine, other) = (Folder(), Folder())
        try mine.vault.put(Data("a pairing".utf8))
        try other.vault.put(Data("another".utf8))
        let seal = "seal"
        try FileManager.default.removeItem(at: mine.url.appending(path: seal))
        try FileManager.default.copyItem(
            at: other.url.appending(path: seal), to: mine.url.appending(path: seal))
        #expect(throws: KeepError.unreadable) { try mine.vault.item() }
    }

    @Test func aWipeTakesWhatsItsOwnAndNothingElse() throws {
        let folder = Folder()
        let vault = folder.vault
        _ = try vault.makeKey(.connection, tag: KeyUse.connection.tag(at: place))
        try vault.put(Data("a pairing".utf8))
        let others = ["forge.db", "keys.key", "forge.phone.xy.connection.key"]
        for name in others { try Data().write(to: folder.url.appending(path: name)) }
        #expect(try vault.keys().count == 1)
        try vault.wipe()
        #expect(folder.files == others.sorted())
        #expect(try vault.item() == nil && vault.keys().isEmpty)
        // With nothing there it's no error.
        try vault.wipe()
        try Folder().vault.wipe()
    }

    @Test func aPairingInPlaceOfAnotherDeletesTheOldKeys() async throws {
        let folder = Folder()
        let pairings = try Pairings(in: folder.vault, folder: folder.url)
        for (at, name) in [(UInt8(1), "One"), (2, "Two")] {
            let place = Data(repeating: at, count: 16)
            let keys = try await pairings.makeKeys(for: place)
            _ = try await pairings.keep(try paired(at: place, mac: name), with: keys, name: "Laptop")
        }
        #expect(try await pairings.current()?.mac == "Two")
        #expect(try folder.vault.keys().count == 1)
        try await pairings.forget()
        #expect(folder.files == ["installed"])
    }

    /// forged's folder is `Application Support/forge`, on a disk that takes
    /// `Forge` for the same.
    @Test func itsFolderIsNeverForgeds() throws {
        let source = try String(
            contentsOf: URL(filePath: #filePath).deletingLastPathComponent()
                .appending(path: "../../Sources/ForgePhone/Keeping/SealedVault.swift"),
            encoding: .utf8)
        #expect(source.contains(#"path: "Forge for Mac""#))
        #expect(!source.lowercased().contains(#"path: "forge""#))
    }
}
#endif
