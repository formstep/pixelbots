import ForgeLink
import ForgeWire
import Foundation
import Testing

@testable import ForgeStore

@MainActor struct FactoryWorkTests {
    private func ready(_ link: FakeLink, factory: String = "acme") async -> FactoryWork {
        link.answer(.factoryWorkState, #"{"paused_at_ms":null}"#)
        let work = FactoryWork(factory: factory, link: link)
        work.connection(true)
        await work.settled()
        _ = link.asked()
        return work
    }

    @Test func readsNeverWriteAndBothActionsAreFactoryScoped() async throws {
        let link = FakeLink()
        let work = await ready(link, factory: "other")
        #expect(work.isAvailable && work.canChange && !work.isPaused)
        #expect(link.written.isEmpty)
        let read = try Wire.decode(WorkParams.self, from: #require(link.last(.factoryWorkState)))
        #expect(read.factory == "other" && read.requestId == nil)

        link.answer(.factoryPause, #"{"paused_at_ms":1234}"#)
        await work.pause()
        #expect(work.pausedAtMs == 1234)
        await work.pause()
        #expect(link.written.count == 1, "an already paused factory isn't paused again")
        link.answer(.factoryResume, #"{"paused_at_ms":null}"#)
        await work.resume()
        await work.resume()
        #expect(!work.isPaused && link.written.count == 2)
        let writes = try link.written.map { try Wire.decode(WorkParams.self, from: $0) }
        #expect(writes.allSatisfy { $0.factory == "other" && $0.requestId != nil })
        #expect(Set(writes.compactMap(\.requestId)).count == 2)
    }

    @Test func unreadDisconnectedAndOlderFactoriesNeverWrite() async {
        let link = FakeLink()
        let work = FactoryWork(factory: "acme", link: link)
        await work.pause()
        await work.resume()
        #expect(!work.isAvailable && !work.canChange)
        link.fail(.factoryWorkState, .refused(RpcError(code: -32601, message: "Unknown method")))
        work.connection(true)
        await work.settled()
        #expect(!work.isAvailable && !work.canChange && work.problem == nil)
        await work.pause()
        await work.resume()
        #expect(link.written.isEmpty)

        link.fail(.factoryWorkState, nil)
        link.answer(.factoryWorkState, #"{"paused_at_ms":1234}"#)
        work.connection(false)
        work.connection(true)
        await work.settled()
        #expect(work.isAvailable && work.isPaused)
        work.connection(false)
        await work.resume()
        #expect(work.isPaused && !work.canChange && link.written.isEmpty)
    }

    @Test func aRefusalKeepsTheKnownStateAndDoesNotRetryTheWrite() async {
        let link = FakeLink()
        let work = await ready(link)
        link.fail(.factoryPause, .refused(RpcError(code: 9, message: "Not allowed")))
        await work.pause()
        await work.settled()
        #expect(!work.isPaused && work.problem == "Not allowed")
        #expect(link.written.count == 1)
        work.refresh()
        await work.settled()
        #expect(link.written.count == 1)
    }

    @Test func aSecondClickCannotRaceAWriteAndEventsAreReadAfterIt() async throws {
        let link = FakeLink()
        let work = await ready(link)
        link.hold(.factoryPause)
        link.answer(.factoryPause, #"{"paused_at_ms":1234}"#)
        let pause = Task { await work.pause() }
        try await until { link.isHolding }
        #expect(work.changing && !work.isPaused && !work.canChange)
        await work.pause()
        await work.resume()
        link.answer(.factoryWorkState, #"{"paused_at_ms":null}"#)
        work.refresh()
        link.letGo()
        await pause.value
        await work.settled()
        #expect(!work.isPaused && work.canChange)
        #expect(link.written.count == 1)
        #expect(link.asked().contains("factory.work_state acme"))
    }

    @Test func disconnectDiscardsAnOldAnswerAndNeverReplaysAWrite() async throws {
        let link = FakeLink()
        let work = await ready(link)
        link.hold(.factoryPause)
        link.answer(.factoryPause, #"{"paused_at_ms":1234}"#)
        let pause = Task { await work.pause() }
        try await until { link.isHolding }
        work.connection(false)
        link.letGo()
        await pause.value
        #expect(!work.isPaused && !work.canChange)
        link.answer(.factoryWorkState, #"{"paused_at_ms":5678}"#)
        work.connection(true)
        await work.settled()
        #expect(work.pausedAtMs == 5678 && work.canChange)
        #expect(link.written.count == 1)
    }

    @Test func failedOrUnreadableReadsNeverEnableTheSwitch() async {
        let link = FakeLink()
        let work = FactoryWork(factory: "acme", link: link)
        link.answer(.factoryWorkState, "[]")
        work.connection(true)
        await work.settled()
        #expect(!work.canChange && !work.isAvailable && work.problem != nil)
        await work.pause()
        #expect(link.written.isEmpty)
    }

    @Test(arguments: [LinkError.cut, .noAnswer])
    func aLostWriteAnswerIsReconciledByReadingOnly(error: LinkError) async {
        let link = FakeLink()
        let work = await ready(link)
        link.fail(.factoryPause, error)
        link.answer(.factoryWorkState, #"{"paused_at_ms":1234}"#)
        await work.pause()
        await work.settled()
        #expect(work.pausedAtMs == 1234 && work.canChange)
        #expect(work.problem != nil && link.written.count == 1)
        #expect(link.asked() == ["factory.pause acme", "factory.work_state acme"])
    }

    @Test func eventsDuringAReadScheduleOneMoreRead() async throws {
        let link = FakeLink()
        let work = await ready(link)
        link.hold(.factoryWorkState)
        work.refresh()
        try await until { link.isHolding }
        #expect(!work.canChange)
        work.refresh()
        work.refresh()
        link.answer(.factoryWorkState, #"{"paused_at_ms":1234}"#)
        link.letGo()
        await work.settled()
        #expect(work.pausedAtMs == 1234 && work.canChange)
        #expect(link.asked() == ["factory.work_state acme", "factory.work_state acme"])
    }

    @Test func sessionRereadsPauseEventsAndReconnects() async throws {
        let world = World()
        world.link.answer(.factoryWorkState, #"{"paused_at_ms":null}"#)
        world.session.start()
        try await world.connect()
        let work = try #require(world.session.work["acme"])
        #expect(work.canChange && !work.isPaused)
        world.link.answer(.factoryWorkState, #"{"paused_at_ms":1234}"#)
        let calls = try await world.happen("factory.paused", "factory:acme")
        #expect(calls.contains("factory.work_state acme"))
        #expect(work.pausedAtMs == 1234)
        world.link.answer(.factoryWorkState, #"{"paused_at_ms":null}"#)
        _ = try await world.happen("factory.resumed", "factory:acme")
        #expect(!work.isPaused)
        world.link.lose(.offline)
        try await world.until { !world.session.isOpen }
        #expect(!work.canChange)
        world.link.answer(.factoryWorkState, #"{"paused_at_ms":5678}"#)
        try await world.connect()
        #expect(work.pausedAtMs == 5678)
        world.session.end()
        #expect(!work.canChange)
    }

    private func until(_ condition: () -> Bool) async throws {
        for _ in 0..<2_000 where !condition() { try await Task.sleep(for: .milliseconds(1)) }
        try #require(condition())
    }
}
