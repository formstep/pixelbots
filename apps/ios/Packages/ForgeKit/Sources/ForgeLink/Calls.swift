import ForgeWire
import Foundation

/// JSON-RPC over the lines of one connection: which answer is whose, how long
/// each may take, and whether the Mac is still there (docs/spec-ios.md
/// §10.1). It's over with its connection.
public actor Calls {
    private struct Request {
        var id: Int
        var line: String
        var limit: Duration
        var answer: CheckedContinuation<Data, any Error>
    }

    private struct Open {
        /// Whether its line was given to the connection.
        var isSent = false
        var answer: CheckedContinuation<Data, any Error>
        var timer: Task<Void, Never>
    }

    private let lines: any Lines
    private let patience: Patience
    private let take: @Sendable (Note) -> Void

    private var last = 0
    /// Sent, without an answer.
    private var open: [Int: Open] = [:]
    /// More than may be open at once.
    private var queue: [Request] = []
    /// The line that's being sent: the next waits for it, so that they go in
    /// the order they were asked in.
    private var sending: Task<Void, Never>?
    private var pinging: Task<Void, Never>?
    private var isSilent = false
    private var isOver = false

    /// `take` gets what the Mac sends without being asked, in its order.
    public init(
        over lines: any Lines, patience: Patience = Patience(),
        take: @escaping @Sendable (Note) -> Void
    ) {
        (self.lines, self.patience, self.take) = (lines, patience, take)
    }

    /// Says hello and reads from then on; `reading` gives why the connection
    /// ended. Without a good answer to the hello it's closed.
    public func begin(
        with params: HelloParams
    ) async throws -> (hello: Hello, reading: Task<any Error, Never>) {
        let reading = Task { await run() }
        do {
            return (try await hello(params), reading)
        } catch {
            await lines.close()
            let end = await reading.value
            // Without an answer, how the connection ended says more.
            throw [.notConnected, .cut].contains(error as? LinkError) ? end : error
        }
    }

    /// Reads until the connection ends, and gives why it did. What still
    /// waits for an answer gets none.
    func run() async -> any Error {
        let why: any Error
        do {
            while true { heard(try await lines.next()) }
        } catch {
            why = error
        }
        isOver = true
        pinging?.cancel()
        for (id, its) in open { end(id, .failure(its.isSent ? LinkError.cut : .notConnected)) }
        queue.forEach { $0.answer.resume(throwing: LinkError.notConnected) }
        queue = []
        return isSilent ? LinkError.noAnswer : why
    }

    /// Ends the connection.
    func end() async { await lines.close() }

    /// Says hello, with what pairs the phone the first time.
    func hello(_ params: HelloParams) async throws -> Hello {
        let limit = params.pair == nil ? patience.hello : patience.pairing
        let result = try await call(ForgeWire.Method.hello.rawValue, Wire.encode(params), within: limit)
        do {
            return try Wire.decode(Hello.self, from: result)
        } catch {
            throw LinkError.unreadable
        }
    }

    /// Asks from now on whether the Mac is still there, and ends the
    /// connection if it isn't. Not before its hello was answered: a phone
    /// that's being paired may send one line and no more.
    public func keepAlive() {
        guard pinging == nil, !isOver else { return }
        pinging = Task {
            while (try? await Task.sleep(for: patience.ping)) != nil {
                do {
                    _ = try await ping()
                } catch LinkError.noAnswer {
                    isSilent = true
                    await lines.close()
                    return
                } catch {
                    // Any answer says that it's there.
                }
            }
        }
    }

    /// Gives the result in JSON: what the Mac sent, but parsed and written
    /// again, so not byte for byte. Throws a `LinkError`.
    public func call(_ method: ForgeWire.Method, _ params: Data) async throws -> Data {
        try await call(method.rawValue, params, within: patience.answer(to: method))
    }

    /// What a phone may not ask, for the link to the forged on this Mac.
    func call(_ method: DeskMethod, _ params: Data) async throws -> Data {
        let limit =
            switch method.waitsFor {
            case .aPhone: patience.pairing
            case .aStart: patience.start
            case .aSignIn: patience.signIn
            case .nothing: method.isWrite ? patience.write : patience.read
            }
        return try await call(method.rawValue, params, within: limit)
    }

    private func call(
        _ method: String, _ params: Data, within limit: Duration
    ) async throws -> Data {
        try await withCheckedThrowingContinuation { answer in
            guard !isOver else {
                answer.resume(throwing: LinkError.notConnected)
                return
            }
            queue.append(request(method, params, within: limit, answer))
            sendNext()
        }
    }

    /// Goes past those that wait their turn.
    private func ping() async throws -> Data {
        try await withCheckedThrowingContinuation { answer in
            guard !isOver else {
                answer.resume(throwing: LinkError.notConnected)
                return
            }
            send(request(ForgeWire.Method.ping.rawValue, Data("{}".utf8), within: patience.pong, answer))
        }
    }

    private func request(
        _ method: String, _ params: Data, within limit: Duration,
        _ answer: CheckedContinuation<Data, any Error>
    ) -> Request {
        last += 1
        let params = String(decoding: params, as: UTF8.self)
        let line =
            #"{"jsonrpc":"2.0","id":\#(last),"method":"\#(method)","params":\#(params)}"#
        return Request(id: last, line: line, limit: limit, answer: answer)
    }

    private func sendNext() {
        while open.count < patience.atOnce, !queue.isEmpty {
            send(queue.removeFirst())
        }
    }

    /// Its time begins now, and not while it waited its turn.
    private func send(_ request: Request) {
        let timer = Task {
            guard (try? await Task.sleep(for: request.limit)) != nil else { return }
            end(request.id, .failure(LinkError.noAnswer))
        }
        open[request.id] = Open(answer: request.answer, timer: timer)
        let before = sending
        sending = Task {
            await before?.value
            await put(request)
        }
    }

    /// Gives its line to the connection. One that doesn't take it for
    /// another reason than its length is over: what waits hears so, and the
    /// next connection starts anew.
    private func put(_ request: Request) async {
        // It gave up while it waited for those before it.
        guard open[request.id] != nil else { return }
        open[request.id]?.isSent = true
        do {
            try await lines.send(request.line)
        } catch is LineIsTooLong {
            end(request.id, .failure(LinkError.tooLong))
        } catch {
            open[request.id]?.isSent = false
            end(request.id, .failure(LinkError.notConnected))
            await lines.close()
        }
    }

    /// An answer nobody waits for any more is nobody's.
    private func end(_ id: Int, _ result: Result<Data, any Error>) {
        guard let ended = open.removeValue(forKey: id) else { return }
        ended.timer.cancel()
        ended.answer.resume(with: result)
        if !isOver { sendNext() }
    }

    var waitingTheirTurn: Int { queue.count }

    // MARK: What the Mac says

    /// A line this app can't read, or of a kind it doesn't know, is passed
    /// over.
    private func heard(_ line: String) {
        let read = try? JSONSerialization.jsonObject(with: Data(line.utf8))
        guard let said = read as? [String: Any] else { return }
        if let id = said["id"] as? Int {
            end(id, Self.answer(in: said))
        } else if let note = Self.note(in: said) {
            take(note)
        }
    }

    private static func answer(in said: [String: Any]) -> Result<Data, any Error> {
        if let result = said["result"], let data = json(result) {
            return .success(data)
        }
        guard let refusal = read(RpcError.self, said["error"]) else {
            return .failure(LinkError.unreadable)
        }
        return .failure(LinkError.refused(refusal))
    }

    private static func note(in said: [String: Any]) -> Note? {
        switch said["method"] as? String {
        case "event": read(EventRecord.self, said["params"]).map(Note.event)
        case "run.delta": read(RunDelta.self, said["params"]).map(Note.delta)
        default: nil
        }
    }

    private static func read<Value: Decodable>(_ type: Value.Type, _ value: Any?) -> Value? {
        value.flatMap(json).flatMap { try? Wire.decode(type, from: $0) }
    }

    private static func json(_ value: Any) -> Data? {
        try? JSONSerialization.data(withJSONObject: value, options: .fragmentsAllowed)
    }
}
