import CryptoKit
import Foundation
import Synchronization

@testable import ForgePhone

/// A Keychain and an Enclave in memory. It outlives the app, as the real ones
/// do, and refuses what a test says.
final class FakeVault: Vault {
    enum Step: Hashable { case makeAnswerKey, delete, remove, put, item, biometry }

    struct State {
        var keys: [KeyName: SoftwareSigner] = [:]
        var items: [String: Data] = [:]
        var hasBiometry = true
        var refuses: Set<Step> = []
        /// How many more changes it takes before the app is killed.
        var lives: Int?
    }
    let state = Mutex(State())

    static let locked = KeepError.refused(-25308)
    struct Killed: Error {}

    func hasBiometry() throws -> Bool {
        try state.withLock { state in
            try Self.pass(.biometry, &state)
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

    func delete(_ name: KeyName) throws {
        try state.withLock { state in
            try Self.change(.delete, &state)
            state.keys[name] = nil
        }
    }

    func accounts() throws -> [String] { state.withLock { Array($0.items.keys) } }

    func item(_ account: String) throws -> Data? {
        try state.withLock { state in
            try Self.pass(.item, &state)
            return state.items[account]
        }
    }

    func put(_ item: Data, at account: String) throws {
        try state.withLock { state in
            try Self.change(.put, &state)
            state.items[account] = item
        }
    }

    func remove(_ account: String) throws {
        try state.withLock { state in
            try Self.change(.remove, &state)
            state.items[account] = nil
        }
    }

    func wipe() throws {
        try state.withLock { state in
            let items = Result { try Self.change(.remove, &state) }
            if case .success = items { state.items = [:] }
            try Self.change(.delete, &state)
            state.keys = [:]
            try items.get()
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
