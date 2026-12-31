import ForgeLink
import Foundation

/// The one pairing this phone has, with its keys: what's kept, and what's
/// deleted when (docs/spec-ios.md §9.1, §9.4).
///
/// There's no way to it but through its start, which deletes what an app that
/// was here before has left in the Keychain.
public actor Pairings {
    private let vault: any Vault
    private let kept: KeptFiles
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
        kept = KeptFiles(folder: folder)
        // Only beside a pairing it could read. A locked phone should refuse to
        // show one; should it say there's none instead, the keys stay too.
        if let pairing = try? Self.pairing(in: vault) {
            Self.deleteKeys(in: vault, but: pairing.keys)
            try? kept.delete(but: pairing)
        }
    }

    /// Where what's kept of a pairing's Mac is: no other pairing's files are
    /// there, and they go with it.
    func folder(of pairing: Pairing) -> URL { kept.folder(of: pairing) }

    /// The pairing to connect by; none if the phone isn't paired.
    ///
    /// Throws `unreadable` if one is there that this app can't read, and
    /// `refused` if iOS doesn't show it, as it should while the phone is
    /// locked (not yet seen on one: docs/spec-ios.md §17). Neither means that
    /// it's not paired, and nothing is deleted.
    public func current() throws -> Pairing? { try Self.pairing(in: vault) }

    /// Signs the connections of a pairing.
    public func signer(for pairing: Pairing) throws -> any PhoneSigner {
        guard let signer = try vault.signer(pairing.connectionKey) else { throw KeepError.noKey }
        return signer
    }

    /// How a pairing's link brings your answers.
    public func answerMeans(of pairing: Pairing) -> AnswerMeans {
        if pairing.isAnswerKeyGone { return .keyGone }
        guard let key = pairing.answerKey else { return .unsigned }
        return .signed(
            by: PairingsKey(mac: pairing.way.mac, name: key, faces: pairing.faces, vault: vault) {
                await self.answerKeyIsGone(from: pairing)
            })
    }

    /// Keeps that with the pairing, so that the next start knows. Should iOS
    /// not let it be written, the next answer finds out again.
    private func answerKeyIsGone(from pairing: Pairing) {
        guard let current = try? Self.pairing(in: vault), current == pairing,
            let item = try? current.withoutAnswerKey().item(), (try? vault.put(item)) != nil
        else { return }
        for key in [pairing.answerKey].compactMap(\.self) { try? vault.delete(key) }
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
            keys = NewKeys(
                place: place, made: connection, madeForAnswers: answers,
                faces: answers == nil ? nil : vault.faces())
        } catch {
            try? vault.delete(connection.name)
            throw error
        }
        making = keys
        // Those of a try that the app didn't live to end. A key could just be
        // made, so the phone isn't locked, and no pairing means there's none.
        do {
            let before = try Self.pairing(in: vault)
            Self.deleteKeys(in: vault, but: keys.names + (before?.keys ?? []))
        } catch {
            // A pairing it can't read may name any of the keys.
        }
        return keys
    }

    /// Keeps a pairing that the Mac confirmed in place of the one before it,
    /// also of one that can't be read, and then deletes that one's keys.
    /// `name` is what the phone called itself.
    ///
    /// If it throws, the pairing before is as it was, and the new keys are
    /// still to `drop`.
    public func keep(
        _ paired: Asking.Paired, with keys: NewKeys, name: String, day: Date = .now
    ) throws -> Pairing {
        guard isMaking(keys), keys.place == paired.way.place else { throw KeepError.otherKeys }
        // Another start may have deleted them meanwhile.
        let there = try vault.keys()
        guard keys.names.allSatisfy(there.contains) else { throw KeepError.otherKeys }
        let pairing = Pairing(paired, keys: keys, name: name, day: day)
        try vault.put(try pairing.item())
        making = nil
        Self.deleteKeys(in: vault, but: pairing.keys)
        // What can't be deleted now is at the next start.
        try? kept.delete(but: pairing)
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

    /// Deletes the pairing, every key and what's kept of the Mac. If it
    /// throws, something is still there.
    public func forget() throws {
        making = nil
        // The files first: without the pairing no start would look for them.
        try kept.delete(but: nil)
        do {
            try vault.wipe()
        } catch {
            // It's still paired, and what you write next needs its place.
            if let left = try? Self.pairing(in: vault) { _ = kept.folder(of: left) }
            throw error
        }
    }

    private func isMaking(_ keys: NewKeys) -> Bool { making?.names == keys.names }

    private static func pairing(in vault: any Vault) throws -> Pairing? {
        try vault.item().map { try Pairing(item: $0) }
    }

    /// A key that can't be deleted opens nothing any more, and is tried again
    /// at the next start.
    private static func deleteKeys(in vault: any Vault, but needed: [KeyName]) {
        for key in (try? vault.keys()) ?? [] where !needed.contains(key) {
            try? vault.delete(key)
        }
    }
}

#if os(iOS)
    extension Pairings {
        /// This phone's. The app calls it once and holds on to the result: a
        /// second start deletes the keys of a try that's under way. Call it
        /// once the app is in front, when the phone is unlocked.
        @concurrent public static func open() async throws -> Pairings {
            try Pairings(
                in: EnclaveVault(), folder: .applicationSupportDirectory.appending(path: "Forge"))
        }
    }
#endif
