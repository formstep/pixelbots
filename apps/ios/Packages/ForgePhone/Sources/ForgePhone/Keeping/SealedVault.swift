#if os(macOS)
import CryptoKit
import Foundation
import LocalAuthentication
import Security

/// A Mac's Secure Enclave, and files in a folder of the app's own: what the
/// Mac app keeps of a Forge on another Mac.
///
/// Not the Keychain, on purpose. An app that isn't signed by a team shares the
/// login Keychain with every other program, and `wipe` there would reach what
/// isn't its own. Here nothing outside `folder` is read or deleted.
///
/// A key's file holds the key as the Enclave wrapped it: only the Enclave of
/// this Mac makes use of it, so a copy of it, or a backup, opens nothing. The
/// pairing holds the door, which is a secret, so it's sealed for a key of the
/// Enclave's too.
struct SealedVault: Vault {
    /// This app's alone.
    let folder: URL
    /// Whether Touch ID is set up. A test says.
    var isBiometrySetUp: @Sendable () throws -> Bool = Biometry.isSetUp

    private static let suite = HPKE.Ciphersuite.P256_SHA256_AES_GCM_256
    private static let use = Data("forge pairing 1".utf8)
    private var pairing: URL { folder.appending(path: "pairing") }
    private var seal: URL { folder.appending(path: "seal") }

    func hasBiometry() throws -> Bool { try isBiometrySetUp() }

    func faces() -> Data? { Biometry.faces() }

    /// Without its owner's password since it started, this Mac opens none.
    /// After that one for connections also works while the screen is locked,
    /// as the app stays open there.
    static func access(_ use: KeyUse) throws -> SecAccessControl {
        var why: Unmanaged<CFError>?
        let access =
            use == .answer
            ? SecAccessControlCreateWithFlags(
                nil, kSecAttrAccessibleWhenUnlockedThisDeviceOnly,
                [.privateKeyUsage, .biometryCurrentSet], &why)
            : SecAccessControlCreateWithFlags(
                nil, kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly, .privateKeyUsage, &why)
        guard let access else { throw KeepError(why) }
        return access
    }

    func makeKey(_ use: KeyUse, tag: String) throws -> MadeKey {
        let key = try Self.asKept {
            try SecureEnclave.P256.Signing.PrivateKey(accessControl: Self.access(use))
        }
        let name = KeyName(
            tag: tag, label: Data(SHA256.hash(data: key.publicKey.x963Representation)))
        try write(key.dataRepresentation, to: file(of: name))
        return MadeKey(name: name, signer: SealedSigner(key: key))
    }

    func keys() throws -> [KeyName] {
        guard FileManager.default.fileExists(atPath: folder.path) else { return [] }
        return try FileManager.default.contentsOfDirectory(atPath: folder.path)
            .compactMap(Self.name(of:))
    }

    func signer(_ name: KeyName) throws -> (any PhoneSigner)? {
        guard let kept = try read(file(of: name)) else { return nil }
        return SealedSigner(
            key: try Self.asKept {
                try SecureEnclave.P256.Signing.PrivateKey(dataRepresentation: kept)
            })
    }

    func signAnswer(_ message: Data, with name: KeyName) throws(NotSigned) -> Data? {
        do {
            guard let kept = try read(file(of: name)) else { return nil }
            let key = try SecureEnclave.P256.Signing.PrivateKey(
                dataRepresentation: kept, authenticationContext: .forAnAnswer())
            return try key.signature(for: message).derRepresentation
        } catch {
            throw NotSigned(error)
        }
    }

    func delete(_ name: KeyName) throws { try remove(file(of: name)) }

    // MARK: The pairing

    func item() throws -> Data? {
        guard let kept = try read(pairing) else { return nil }
        guard let sealed = try? PropertyListDecoder().decode(Sealed.self, from: kept),
            let key = try read(seal)
        else { throw KeepError.unreadable }
        let opens = try Self.asKept {
            try SecureEnclave.P256.KeyAgreement.PrivateKey(dataRepresentation: key)
        }
        do {
            var recipient = try HPKE.Recipient(
                privateKey: opens, ciphersuite: Self.suite, info: Self.use,
                encapsulatedKey: sealed.key)
            return try recipient.open(sealed.text)
        } catch is CryptoKitError {
            throw KeepError.unreadable
        }
    }

    func put(_ item: Data) throws {
        var sender = try HPKE.Sender(
            recipientKey: try sealer().publicKey, ciphersuite: Self.suite, info: Self.use)
        let text = try sender.seal(item)
        let sealed = Sealed(key: sender.encapsulatedKey, text: text)
        try write(try PropertyListEncoder().encode(sealed), to: pairing)
    }

    func wipe() throws {
        // What's its own by name: should the folder ever be another's, that
        // one's files stay.
        let names = Result { try keys() }
        let all = [pairing, seal] + ((try? names.get()) ?? []).map(file(of:))
        let gone = all.map { file in Result { try remove(file) } }
        _ = try names.get()
        for one in gone { try one.get() }
    }

    private struct Sealed: Codable {
        var key: Data
        var text: Data
    }

    /// The key the pairing is sealed for, made with the first one.
    private func sealer() throws -> SecureEnclave.P256.KeyAgreement.PrivateKey {
        if let kept = try read(seal),
            let key = try? SecureEnclave.P256.KeyAgreement.PrivateKey(dataRepresentation: kept)
        {
            return key
        }
        let key = try Self.asKept {
            try SecureEnclave.P256.KeyAgreement.PrivateKey(accessControl: Self.access(.connection))
        }
        try write(key.dataRepresentation, to: seal)
        return key
    }

    // MARK: Files

    /// `forge.phone.<place>.connection.<label>.key`
    private func file(of name: KeyName) -> URL {
        folder.appending(path: "\(name.tag).\(name.label.hex).key", directoryHint: .notDirectory)
    }

    private static func name(of file: String) -> KeyName? {
        let named = /(forge\.phone\.[0-9a-f]+\.(?:connection|answer))\.([0-9a-f]{64})\.key/
        guard let its = file.wholeMatch(of: named)?.output, let label = Data(hex: its.2) else {
            return nil
        }
        return KeyName(tag: String(its.1), label: label)
    }

    private func read(_ file: URL) throws -> Data? {
        do {
            return try Data(contentsOf: file)
        } catch CocoaError.fileReadNoSuchFile {
            return nil
        }
    }

    /// For its owner alone, from its first byte on, and whole or not at all.
    private func write(_ data: Data, to file: URL) throws {
        let files = FileManager.default
        try files.createDirectory(at: folder, withIntermediateDirectories: true)
        try files.setAttributes([.posixPermissions: 0o700], ofItemAtPath: folder.path)
        let new = folder.appending(path: "new-\(UUID().uuidString)")
        guard
            files.createFile(
                atPath: new.path, contents: data, attributes: [.posixPermissions: 0o600])
        else { throw CocoaError(.fileWriteUnknown) }
        do {
            _ = try files.replaceItemAt(file, withItemAt: new)
        } catch {
            try? files.removeItem(at: new)
            throw error
        }
    }

    private func remove(_ file: URL) throws {
        do {
            try FileManager.default.removeItem(at: file)
        } catch CocoaError.fileNoSuchFile {
            // It's gone, as it should be.
        }
    }

    /// The Enclave's refusals as the phone's.
    private static func asKept<Value>(_ make: () throws -> Value) throws -> Value {
        do {
            return try make()
        } catch let error as KeepError {
            throw error
        } catch {
            throw KeepError(refusal: error as NSError)
        }
    }
}

/// A key the Enclave made and never gives away. One for answers asks for
/// Touch ID each time.
final class SealedSigner: PhoneSigner {
    private let key: SecureEnclave.P256.Signing.PrivateKey

    init(key: SecureEnclave.P256.Signing.PrivateKey) { self.key = key }

    func publicKey() -> Data { key.publicKey.derRepresentation }

    func sign(message: Data) throws -> Data {
        try key.signature(for: message).derRepresentation
    }
}

extension KeepError {
    fileprivate init(_ why: Unmanaged<CFError>?) {
        guard let why else {
            self = .refused(0)
            return
        }
        self.init(refusal: why.takeRetainedValue() as Error as NSError)
    }
}

extension Pairings {
    /// The Mac app's, for a Forge on another Mac. The app calls it once and
    /// holds on to the result, as on a phone.
    @concurrent static func open(in folder: URL) async throws -> Pairings {
        try Pairings(
            in: SealedVault(folder: folder.appending(path: "keys", directoryHint: .isDirectory)),
            folder: folder)
    }
}

extension PhoneKeeper {
    /// `client` is what the app calls itself, such as `forge-mac/0.1`; `name`
    /// is this Mac's, which the other one shows in its list.
    ///
    /// The app keeps it all in `folder`, by itself `Forge for Mac`. That's
    /// never `Forge`: on a disk that doesn't tell capitals apart that's
    /// forged's own folder, `Application Support/forge`.
    public init(
        client: String, name: String,
        folder: URL = .applicationSupportDirectory.appending(
            path: "Forge for Mac", directoryHint: .isDirectory)
    ) {
        self.init(
            client: client, open: { try await Pairings.open(in: folder) },
            pairer: { Pairer($0, name: name, client: client) })
    }
}
#endif
