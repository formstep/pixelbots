import ForgeWire

extension FactoryStore {
    /// Puts files back as they were before a command threw them away. What's
    /// there now is saved first, so this can be undone the same way.
    public func putBack(_ snapshot: SnapshotInfo) async -> String? {
        await change(.gitRestore, RestoreParams(factory: id, id: snapshot.id), then: .snapshots)
    }

    /// Keeps a document at the top for everybody, or no longer.
    public func pin(_ document: DocumentInfo, _ isPinned: Bool) async -> String? {
        let its = PinParams(factory: id, id: document.id, pinned: isPinned)
        let problem = await change(.documentPin, its, then: .documents)
        ask(.document(document.id))
        return problem
    }

    /// Which workflow a card goes through once it's in Ready; none is the
    /// factory's own way.
    public func set(_ card: CardInfo, workflow: String?) async -> String? {
        guard let version = card.version else { return Self.cantRead }
        let its = CardWorkflowParams(
            factory: id, number: card.number, version: version, workflow: workflow)
        return await change(.cardEdit, its, then: .card(card.number))
    }
}
