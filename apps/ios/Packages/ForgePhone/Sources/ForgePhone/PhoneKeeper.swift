import ForgeLink

/// The pairing of this phone for the screens: its keys, the way to its Mac,
/// and how it gets another.
public actor PhoneKeeper: MacKeeper {
    private let client: String
    private let open: @Sendable () async throws -> Pairings
    private let pairer: @Sendable (Pairings) -> Pairer
    /// Once it came through it's held on to: a second start would delete the
    /// keys of a try that's under way.
    private var opening: Task<Pairings, any Error>?

    init(
        client: String, open: @escaping @Sendable () async throws -> Pairings,
        pairer: @escaping @Sendable (Pairings) -> Pairer
    ) {
        (self.client, self.open, self.pairer) = (client, open, pairer)
    }

    public nonisolated func reading(of text: String) -> CodeReading {
        switch PastedCode(text) {
        case .code: .code
        case .newer: .newer
        case .none: .none
        }
    }

    public func current() async throws(KeysEnd) -> KeptMac? {
        let pairings: Pairings
        do {
            pairings = try await opened()
        } catch {
            throw .closed
        }
        do {
            guard let pairing = try await pairings.current() else { return nil }
            let signer = try await pairings.signer(for: pairing)
            let answers = await pairings.answerMeans(of: pairing)
            let link = LastingLink(
                pairing.way, signer: signer, client: client, answerMeans: answers)
            let folder = await pairings.folder(of: pairing)
            return KeptMac(name: pairing.mac, number: pairing.number, link: link, folder: folder)
        } catch KeepError.unreadable, KeepError.noKey {
            throw .unreadable
        } catch {
            throw .closed
        }
    }

    public func pair(
        with text: String, show: @escaping @Sendable (String) async -> Void
    ) async throws(PairingEnd) {
        guard case .code(let code) = PastedCode(text) else { throw .badCode }
        let pairings: Pairings
        do {
            pairings = try await opened()
        } catch {
            throw .notKept
        }
        _ = try await pairer(pairings).pair(with: code, show: show)
    }

    public func forget() async throws { try await opened().forget() }

    /// One that failed is tried again, as nothing is under way then.
    private func opened() async throws -> Pairings {
        let task = opening ?? Task { [open] in try await open() }
        opening = task
        do {
            return try await task.value
        } catch {
            if opening == task { opening = nil }
            throw error
        }
    }
}

#if os(iOS)
    extension PhoneKeeper {
        /// `client` is what the app calls itself, such as `forge-ios/0.1`.
        public init(client: String) {
            self.init(
                client: client, open: { try await Pairings.open() },
                pairer: { Pairer($0, name: PhoneModel.name, client: client) })
        }
    }
#endif
