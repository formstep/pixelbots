import ForgeDemo
import ForgeLink
import ForgeWire
import Foundation
import Synchronization
import Testing

@testable import ForgeStore

/// Ownership changes must be visible without leaving and reopening the page.
@MainActor
@Suite struct ProjectDocumentsTests {
    private final class Counting: DeskLink {
        private let demo = DemoLink()
        private let reads = Mutex(0)
        var states: AsyncStream<LinkState> { demo.states }
        var notes: AsyncStream<Note> { demo.notes }
        var count: Int { reads.withLock { $0 } }
        func connect() { demo.connect() }
        func close() { demo.close() }
        func call(_ method: ForgeWire.Method, _ params: Data) async throws -> Data {
            try await demo.call(method, params)
        }
        func call(_ method: DeskMethod, _ params: Data) async throws -> Data {
            if method == .documentList || method == .documentGet { reads.withLock { $0 += 1 } }
            return try await demo.call(method, params)
        }
    }

    @Test(arguments: ["approval.resolved", "project.deleted"])
    func ownershipChangesRefreshBothListAndOpenDocument(_ kind: String) async {
        let link = Counting()
        let store = FactoryStore(id: "acme", link: link, clock: .demo())
        store.show([.documents, .document(2)])
        await store.settled()
        let before = link.count
        store.take(EventRecord(seq: 900, factory: "acme", kind: kind, subject: "x:1"), isShown: true)
        await store.settled()
        #expect(link.count == before + 2)
    }
}
