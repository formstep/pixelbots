import Foundation

/// The one pairing this phone has, with its keys: what's kept, and what's
/// deleted when (docs/spec-ios.md §9.1, §9.4).
///
/// There's no way to it but through its start, which deletes what an app that
/// was here before has left in the Keychain.
public actor Pairings {
    private let vault: any Vault
    /// Of the try at pairing that's under way.
    private var making: NewKeys?

    /// Throws if this is the first start since the app was installed and not
    /// all could be deleted, or if it can't tell. The next start tries again.
    init(in vault: any Vault, folder: URL) throws {
        let start = FirstStart(folder: folder)
        if try start.isFirst() {
            try vault.wipe()
            try start.isOver()
        }
        self.vault = vault
        // Only beside a pairing it could read: a locked phone may show none
        // where there is one.
        if let all = try? Self.all(in: vault), !all.isEmpty { Self.tidy(vault, sparing: []) }
    }

    /// The pairing to connect by; none if the phone isn't paired.
    ///
    /// Throws `unreadable` if one is there that this app can't read, and
    /// `refused` while the phone is locked. Neither means that it's not
    /// paired, and nothing is deleted.
    public func current() throws -> Pairing? {
        Self.newest(of: try Self.all(in: vault))
    }

    /// Signs the connections of a pairing.
    public func signer(for pairing: Pairing) throws -> any PhoneSigner {
        guard let signer = try vault.signer(pairing.connectionKey) else { throw KeepError.noKey }
        return signer
    }

    /// Makes the keys to pair with the Mac at this place. Then either `keep`
    /// or `drop` them; the pairing before stays as it is until `keep`.
    ///
    /// Throws if a key can't be made. Only a phone without Face ID and Touch
    /// ID goes on without a key for answers.
    public func makeKeys(for place: Data) throws -> NewKeys {
        let connection = try vault.makeKey(.connection, tag: KeyUse.connection.tag(at: place))
        let keys: NewKeys
        do {
            let answers =
                try vault.hasBiometry()
                ? vault.makeKey(.answer, tag: KeyUse.answer.tag(at: place)) : nil
            keys = NewKeys(place: place, made: connection, madeForAnswers: answers)
        } catch {
            try? vault.delete(connection.name)
            throw error
        }
        making = keys
        // Those of a try that the app didn't live to end. A key could just be
        // made, so the phone isn't locked.
        Self.tidy(vault, sparing: keys.names)
        return keys
    }

    /// Keeps a pairing that the Mac confirmed, and then deletes the one
    /// before it. `name` is what the phone called itself.
    ///
    /// If it throws, the pairing before is as it was, and the new keys are
    /// still to `drop`.
    public func keep(
        _ paired: Asking.Paired, with keys: NewKeys, name: String, day: Date = .now
    ) throws -> Pairing {
        guard isMaking(keys), keys.place == paired.way.place else { throw KeepError.otherKeys }
        let before = try vault.accounts()
        var order = 0
        for account in before {
            do {
                order = max(order, try Self.pairing(at: account, in: vault)?.order ?? 0)
            } catch KeepError.unreadable {
                // It goes, as any other.
            }
        }
        let pairing = Pairing(paired, keys: keys, name: name, day: day, order: order + 1)
        try vault.put(try pairing.item(), at: pairing.account)
        making = nil
        // What can't be deleted now is at the next start.
        for account in before where account != pairing.account { try? vault.remove(account) }
        Self.tidy(vault, sparing: [])
        return pairing
    }

    /// Deletes the keys of a pairing that didn't come through. Keys that were
    /// kept meanwhile stay, as when you cancel while the Mac's yes comes in.
    public func drop(_ keys: NewKeys) throws {
        guard isMaking(keys) else { return }
        var failure: (any Error)?
        for name in keys.names {
            do { try vault.delete(name) } catch { failure = failure ?? error }
        }
        if let failure { throw failure }
        making = nil
    }

    /// Deletes the pairing and every key. If it throws, something is still
    /// there.
    public func forget() throws {
        making = nil
        try vault.wipe()
    }

    private func isMaking(_ keys: NewKeys) -> Bool { making?.names == keys.names }

    private static func pairing(at account: String, in vault: any Vault) throws -> Pairing? {
        try vault.item(account).map { try Pairing(item: $0, at: account) }
    }

    private static func all(in vault: any Vault) throws -> [Pairing] {
        try vault.accounts().compactMap { try pairing(at: $0, in: vault) }
    }

    private static func newest(of all: [Pairing]) -> Pairing? {
        all.max { $0.order < $1.order }
    }

    /// Deletes what neither the newest pairing nor `new` needs. What can't be
    /// deleted opens nothing any more, and is tried again the next time.
    private static func tidy(_ vault: any Vault, sparing new: [KeyName]) {
        // A pairing it can't read may name any of the keys.
        guard let all = try? all(in: vault) else { return }
        let newest = newest(of: all)
        for old in all where old != newest { try? vault.remove(old.account) }
        let needed = new + (newest?.keys ?? [])
        for key in (try? vault.keys()) ?? [] where !needed.contains(key) {
            try? vault.delete(key)
        }
    }
}

#if os(iOS)
    extension Pairings {
        /// This phone's. Ask for it once the app is in front, when the phone
        /// is unlocked.
        @concurrent public static func open() async throws -> Pairings {
            try Pairings(
                in: EnclaveVault(), folder: .applicationSupportDirectory.appending(path: "Forge"))
        }
    }
#endif
