import CryptoKit
import Foundation
import LocalAuthentication
import Synchronization

@testable import ForgePhone

/// A Keychain and an Enclave in memory. It outlives the app, as the real ones
/// do, and refuses what a test says.
final class FakeVault: Vault {
    enum Step: Hashable { case makeAnswerKey, delete, remove, put, item, biometry }

    struct State {
        var keys: [KeyName: SoftwareSigner] = [:]
        var item: Data?
        /// Says there's no pairing where there is one.
        var hidesItem = false
        var hasBiometry = true
        /// Turned off for the app in Settings.
        var isBiometryOff = false
        var refuses: Set<Step> = []
        /// What stands for the faces set up now.
        var faces: Data? = Data("yours".utf8)
        /// Why the answer key doesn't sign.
        var notSigned: NotSigned?
        /// How many more changes it takes before the app is killed.
        var lives: Int?
    }
    let state = Mutex(State())

    static let locked = KeepError.refused(-25308)
    struct Killed: Error {}

    func hasBiometry() throws -> Bool {
        try state.withLock { state in
            try Self.pass(.biometry, &state)
            let off = NSError(domain: LAErrorDomain, code: LAError.biometryNotAvailable.rawValue)
            if state.isBiometryOff { return try Biometry.isSetUp(can: false, off, kind: .faceID) }
            return state.hasBiometry
        }
    }

    func makeKey(_ use: KeyUse, tag: String) throws -> MadeKey {
        try state.withLock { state in
            try Self.change(use == .answer ? .makeAnswerKey : nil, &state)
            let signer = SoftwareSigner()
            let label = Data(Insecure.SHA1.hash(data: signer.publicKey()))
            let name = KeyName(tag: tag, label: label)
            state.keys[name] = signer
            return MadeKey(name: name, signer: signer)
        }
    }

    func keys() throws -> [KeyName] { state.withLock { Array($0.keys.keys) } }

    func signer(_ name: KeyName) throws -> (any PhoneSigner)? { state.withLock { $0.keys[name] } }

    func faces() -> Data? { state.withLock(\.faces) }

    func signAnswer(_ message: Data, with name: KeyName) throws(NotSigned) -> Data? {
        let (signer, why) = state.withLock { ($0.keys[name], $0.notSigned) }
        if let why { throw why }
        do { return try signer?.sign(message: message) } catch { throw NotSigned(error) }
    }

    func delete(_ name: KeyName) throws {
        try state.withLock { state in
            try Self.change(.delete, &state)
            state.keys[name] = nil
        }
    }

    func item() throws -> Data? {
        try state.withLock { state in
            try Self.pass(.item, &state)
            return state.hidesItem ? nil : state.item
        }
    }

    func put(_ item: Data) throws {
        try state.withLock { state in
            try Self.change(.put, &state)
            state.item = item
        }
    }

    func wipe() throws {
        try state.withLock { state in
            let item = Result { try Self.change(.remove, &state) }
            if case .success = item { state.item = nil }
            try Self.change(.delete, &state)
            state.keys = [:]
            try item.get()
        }
    }

    private static func pass(_ step: Step, _ state: inout State) throws {
        if state.lives == 0 { throw Killed() }
        if state.refuses.contains(step) { throw locked }
    }

    private static func change(_ step: Step?, _ state: inout State) throws {
        if let step { try pass(step, &state) }
        if let lives = state.lives {
            guard lives > 0 else { throw Killed() }
            state.lives = lives - 1
        }
    }
}
