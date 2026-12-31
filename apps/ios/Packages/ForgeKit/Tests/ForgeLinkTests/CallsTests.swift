import ForgeWire
import Foundation
import Synchronization
import Testing

@testable import ForgeLink

/// A Mac's end in a test's hands: it sees each line and says what it likes.
private final class MacEnd: Lines {
    struct Cut: Error {}

    let sent: AsyncStream<String>
    private let sending: AsyncStream<String>.Continuation
    private let coming: AsyncThrowingStream<String, any Error>
    private let says: AsyncThrowingStream<String, any Error>.Continuation

    init() {
        (sent, sending) = AsyncStream.makeStream()
        (coming, says) = AsyncThrowingStream.makeStream()
    }

    private let count = Mutex(0)
    /// How many lines it was sent.
    var heard: Int { count.withLock(\.self) }

    /// What it does with the lines it's given from now on, if not take them.
    let fails = Mutex<(any Error)?>(nil)

    func send(_ line: String) throws {
        if let why = fails.withLock(\.self) { throw why }
        count.withLock { $0 += 1 }
        sending.yield(line)
    }

    func next() async throws -> String {
        for try await line in coming { return line }
        throw Cut()
    }

    private let closed = Mutex(false)
    /// Whether this end closed it.
    var isClosed: Bool { closed.withLock(\.self) }

    func close() {
        closed.withLock { $0 = true }
        cut()
    }

    func say(_ line: String) { says.yield(line) }
    func cut() { says.finish(throwing: Cut()) }
}

/// Calls over such an end, with what they told of.
private struct Talk {
    let mac = MacEnd()
    let calls: Calls
    let notes: AsyncStream<Note>
    let end: Task<any Error, Never>

    init(_ change: (inout Patience) -> Void = { _ in }) {
        var patience = Patience()
        change(&patience)
        let (notes, note) = AsyncStream<Note>.makeStream()
        let calls = Calls(over: mac, patience: patience) { note.yield($0) }
        (self.calls, self.notes) = (calls, notes)
        end = Task { await calls.run() }
    }

    func asks(_ method: ForgeWire.Method, _ params: String = "{}") -> Task<String, any Error> {
        Task { [calls] in
            String(decoding: try await calls.call(method, Data(params.utf8)), as: UTF8.self)
        }
    }

    /// Until one call waits its turn. It gives up, so that a call that never
    /// has to wait fails its test and doesn't hang it.
    func oneWaits() async throws {
        for _ in 0..<2_000 where await calls.waitingTheirTurn == 0 {
            try await Task.sleep(for: .milliseconds(1))
        }
        try #require(await calls.waitingTheirTurn == 1)
    }

    /// The next `count` lines it was sent.
    func hears(_ count: Int = 1) async throws -> [[String: Any]] {
        var heard: [[String: Any]] = []
        for await line in mac.sent.prefix(count) {
            let read = try JSONSerialization.jsonObject(with: Data(line.utf8))
            heard.append(try #require(read as? [String: Any]))
        }
        return heard
    }
}

private func id(_ heard: [String: Any]) throws -> Int { try #require(heard["id"] as? Int) }

@Test(.timeLimit(.minutes(1)))
func anAnswerGoesToWhoAskedForIt() async throws {
    let talk = Talk()
    let bots = talk.asks(.botList, #"{"factory":"acme"}"#)
    let first = try #require(try await talk.hears().first)
    #expect(first["jsonrpc"] as? String == "2.0")
    #expect(first["method"] as? String == "bot.list")
    #expect(first["params"] as? [String: String] == ["factory": "acme"])
    let runs = talk.asks(.runList)
    let second = try #require(try await talk.hears().first)

    talk.mac.say(#"{"jsonrpc":"2.0","id":\#(try id(second)),"result":["runs"]}"#)
    talk.mac.say(#"{"jsonrpc":"2.0","id":\#(try id(first)),"result":null}"#)
    #expect(try await runs.value == #"["runs"]"#)
    #expect(try await bots.value == "null")
}

@Test(.timeLimit(.minutes(1)))
func aRefusalIsForgedsAndWhatCantBeReadIsSaid() async throws {
    let talk = Talk()
    let refused = talk.asks(.boardShow)
    var asked = try id(try #require(try await talk.hears().first))
    talk.mac.say(#"{"id":\#(asked),"error":{"code":4,"message":"no such project","data":[1]}}"#)
    await #expect(throws: LinkError.refused(RpcError(code: 4, message: "no such project"))) {
        try await refused.value
    }
    let odd = talk.asks(.boardShow)
    asked = try id(try #require(try await talk.hears().first))
    talk.mac.say(#"{"id":\#(asked),"error":"no"}"#)
    await #expect(throws: LinkError.unreadable) { try await odd.value }
}

/// What isn't known never ends the connection.
@Test(.timeLimit(.minutes(1)))
func whatTheMacTellsComesInItsOrder() async throws {
    let talk = Talk()
    for line in [
        "no JSON", "[1]", #"{"id":99,"result":1}"#, #"{"method":"new.kind","params":{}}"#,
        #"{"method":"event","params":{"seq":"no number"}}"#,
        #"{"method":"event","params":{"seq":7,"factory":"acme","kind":"run.queued","subject":"run:1"}}"#,
        """
        {"method":"run.delta","params":{"factory":"acme","run":1,"run_id":"r","reply":0,\
        "bot":"qa","channel":"all","text":"Hi"}}
        """,
    ] { talk.mac.say(line) }
    var heard: [Note] = []
    for await note in talk.notes.prefix(2) { heard.append(note) }
    let event = EventRecord(seq: 7, factory: "acme", kind: "run.queued", subject: "run:1")
    let delta = RunDelta(
        factory: "acme", run: 1, runId: "r", reply: 0, bot: "qa", channel: "all", text: "Hi")
    #expect(heard == [.event(event), .delta(delta)])
}

@Test(.timeLimit(.minutes(1)))
func onlySoManyAreAskedAtOnceAndTheRestWait() async throws {
    let talk = Talk { $0.atOnce = 2 }
    let asked = (0..<3).map { _ in talk.asks(.botList) }
    let first = try await talk.hears(2)
    try await talk.oneWaits()
    talk.mac.say(#"{"id":\#(try id(first[0])),"result":1}"#)
    let third = try await talk.hears()
    for heard in [first[1]] + third { talk.mac.say(#"{"id":\#(try id(heard)),"result":1}"#) }
    for call in asked { #expect(try await call.value == "1") }
}

@Test(.timeLimit(.minutes(1)))
func aCallWithoutAnAnswerEndsAndTheConnectionGoesOn() async throws {
    let talk = Talk { ($0.read, $0.atOnce) = (.milliseconds(20), 1) }
    let slow = talk.asks(.botList)
    let late = try id(try #require(try await talk.hears().first))
    await #expect(throws: LinkError.noAnswer) { try await slow.value }
    // Its answer comes after all, and is nobody's.
    talk.mac.say(#"{"id":\#(late),"result":"late"}"#)
    let post = talk.asks(.channelPost)
    let next = try id(try #require(try await talk.hears().first))
    #expect(next != late)
    talk.mac.say(#"{"id":\#(next),"result":"new"}"#)
    #expect(try await post.value == #""new""#)
}

@Test(.timeLimit(.minutes(1)))
func whatWaitsWhenTheConnectionEndsHearsSo() async throws {
    let talk = Talk { $0.atOnce = 1 }
    // One after the other: two tasks started at once go in either order.
    let sent = talk.asks(.botList)
    _ = try await talk.hears()
    let waiting = talk.asks(.runList)
    try await talk.oneWaits()
    talk.mac.cut()
    // The first may have been done, and the second can't have been.
    await #expect(throws: LinkError.cut) { try await sent.value }
    await #expect(throws: LinkError.notConnected) { try await waiting.value }
    #expect(await talk.end.value is MacEnd.Cut)
    await #expect(throws: LinkError.notConnected) { try await talk.asks(.botList).value }
}

@Test(.timeLimit(.minutes(1)))
func linesGoInTheOrderTheyWereAskedIn() async throws {
    let talk = Talk { $0.atOnce = 50 }
    let calls = (0..<50).map { talk.asks(.channelPost, "[\($0)]") }
    let ids = try await talk.hears(50).map(id)
    #expect(ids == ids.sorted())
    talk.mac.cut()
    for call in calls { _ = await call.result }
}

/// Nothing of it was sent, and the others go on.
@Test(.timeLimit(.minutes(1)))
func aLineThatsTooLongIsSaidAndTheConnectionGoesOn() async throws {
    let talk = Talk()
    talk.mac.fails.withLock { $0 = LineIsTooLong() }
    await #expect(throws: LinkError.tooLong) { try await talk.asks(.channelPost).value }
    talk.mac.fails.withLock { $0 = nil }
    #expect(!talk.mac.isClosed)
    let next = talk.asks(.botList)
    talk.mac.say(#"{"id":\#(try id(try #require(try await talk.hears().first))),"result":1}"#)
    #expect(try await next.value == "1")
}

/// Whoever still waits would wait for an answer that can't come.
@Test(.timeLimit(.minutes(1)))
func aConnectionThatTakesNoLineIsEnded() async throws {
    let talk = Talk()
    let sent = talk.asks(.channelPost)
    _ = try await talk.hears()
    talk.mac.fails.withLock { $0 = MacEnd.Cut() }
    await #expect(throws: LinkError.notConnected) { try await talk.asks(.botList).value }
    await #expect(throws: LinkError.cut) { try await sent.value }
    #expect(talk.mac.isClosed)
}

/// A phone that's being paired may send its hello and nothing else, so no
/// ping goes out before somebody says so.
@Test(.timeLimit(.minutes(1)))
func aMacThatAnswersNoPingIsGone() async throws {
    let talk = Talk { ($0.ping, $0.pong) = (.milliseconds(1), .milliseconds(500)) }
    let hello = Task { [calls = talk.calls] in
        try await calls.hello(HelloParams(client: "forge-ios/test", phone: 1))
    }
    let first = try #require(try await talk.hears().first)
    #expect(first["method"] as? String == "session.hello")
    try await Task.sleep(for: .milliseconds(50))
    #expect(talk.mac.heard == 1)
    talk.mac.say(#"{"id":\#(try id(first)),"result":{"mac":"studio"}}"#)
    #expect(try await hello.value == Hello(mac: "studio"))

    await talk.calls.keepAlive()
    let ping = try #require(try await talk.hears().first)
    #expect(ping["method"] as? String == "session.ping")
    #expect(try id(ping) == id(first) + 1)
    talk.mac.say(#"{"id":\#(try id(ping)),"error":{"code":9,"message":"busy"}}"#)
    let next = try #require(try await talk.hears().first)
    #expect(next["method"] as? String == "session.ping")
    #expect(await talk.end.value as? LinkError == .noAnswer)
}

/// A connection that begins, and what the Mac says to its hello.
private func begins(
    _ mac: MacEnd, _ answers: (Int) -> Void
) async throws -> (hello: Hello, reading: Task<any Error, Never>) {
    let calls = Calls(over: mac) { _ in }
    let begun = Task { try await calls.begin(with: HelloParams(client: "forge-ios/test", phone: 1)) }
    for await line in mac.sent.prefix(1) {
        let heard = try JSONSerialization.jsonObject(with: Data(line.utf8)) as? [String: Any]
        answers(try id(try #require(heard)))
    }
    return try await begun.value
}

@Test(.timeLimit(.minutes(1)))
func aConnectionBeginsWithItsHelloAndSaysHowItEnded() async throws {
    let mac = MacEnd()
    let begun = try await begins(mac) { mac.say(#"{"id":\#($0),"result":{"mac":"studio"}}"#) }
    #expect(begun.hello == Hello(mac: "studio"))
    #expect(!mac.isClosed)
    mac.cut()
    #expect(await begun.reading.value is MacEnd.Cut)
}

@Test(.timeLimit(.minutes(1)))
func aConnectionWhoseHelloIsRefusedIsClosed() async throws {
    let mac = MacEnd()
    await #expect(throws: LinkError.refused(RpcError(code: 4, message: "no"))) {
        try await begins(mac) { mac.say(#"{"id":\#($0),"error":{"code":4,"message":"no"}}"#) }
    }
    #expect(mac.isClosed)
}

/// "Not connected" alone would hide why.
@Test(.timeLimit(.minutes(1)))
func aConnectionThatEndsBeforeItsHelloIsAnsweredSaysWhy() async throws {
    let mac = MacEnd()
    await #expect(throws: MacEnd.Cut.self) { try await begins(mac) { _ in mac.cut() } }
    #expect(mac.isClosed)
}

/// Each has its own time: an answer to a write says whether it was done.
@Test func aWriteIsWaitedForLongerThanARead() {
    let patience = Patience()
    #expect(patience.answer(to: .channelPost) == .seconds(30))
    #expect(patience.answer(to: .runCancel) == .seconds(30))
    #expect(patience.answer(to: .channelHistory) == .seconds(15))
}
