#if os(macOS)
import ForgeWire
import Foundation
import Repository
import Testing

@testable import ForgeLink

/// A socket in a temporary folder and what answers each line on it. `nil`
/// hangs up.
private final class MadeUpSocket: Sendable {
    let path: String
    private let listener: Int32

    init(_ answer: @escaping @Sendable (String) -> Data?) throws {
        // Short, since a socket's path may have 103 bytes.
        path = NSTemporaryDirectory() + "f-\(UInt32.random(in: 0 ... .max)).sock"
        let listener = socket(AF_UNIX, SOCK_STREAM, 0)
        self.listener = listener
        var address = sockaddr_un()
        address.sun_family = sa_family_t(AF_UNIX)
        withUnsafeMutableBytes(of: &address.sun_path) { room in
            room.copyBytes(from: path.utf8.prefix(room.count - 1))
        }
        let bound = withUnsafePointer(to: &address) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                bind(listener, $0, socklen_t(MemoryLayout<sockaddr_un>.size))
            }
        }
        try #require(bound == 0 && listen(listener, 4) == 0)
        Thread.detachNewThread {
            while case let peer = accept(listener, nil, nil), peer >= 0 {
                Thread.detachNewThread { Self.serve(peer, answer) }
            }
        }
    }

    private static func serve(_ peer: Int32, _ answer: (String) -> Data?) {
        let file = FileHandle(fileDescriptor: peer, closeOnDealloc: true)
        var said = Data()
        while case let more = file.availableData, !more.isEmpty {
            said.append(more)
            while let end = said.firstIndex(of: UInt8(ascii: "\n")) {
                let line = String(decoding: said[..<end], as: UTF8.self)
                said = Data(said[(end + 1)...])
                guard let words = answer(line) else { return }
                try? file.write(contentsOf: words)
            }
        }
    }

    deinit {
        close(listener)
        unlink(path)
    }
}

private func lines(to made: MadeUpSocket) async throws -> SocketLines {
    let lines = SocketLines(to: made.path)
    try await lines.open()
    return lines
}

@Test(.timeLimit(.minutes(1))) func aLineIsReadWholeHoweverItComes() async throws {
    let long = String(repeating: "é", count: 400_000)
    let made = try MadeUpSocket { Data("\($0) 1\n\($0) 2\n\(long)\n".utf8) }
    let lines = try await lines(to: made)
    try await lines.send("a")
    #expect(try await lines.next() == "a 1")
    #expect(try await lines.next() == "a 2")
    #expect(try await lines.next() == long)
}

@Test(.timeLimit(.minutes(1))) func aLineWithoutAnEndIsRefused() async throws {
    let made = try MadeUpSocket { _ in Data(count: SocketLines.longest + 1) }
    let lines = try await lines(to: made)
    try await lines.send("a")
    await #expect(throws: SocketLines.End.tooLong) { try await lines.next() }
}

@Test(.timeLimit(.minutes(1))) func aSocketNobodyIsAtIsSaidSo() async throws {
    let lines = SocketLines(to: NSTemporaryDirectory() + "nobody.sock")
    await #expect(throws: SocketLines.End.notThere) { try await lines.open() }
}

@Test(.timeLimit(.minutes(1))) func hangingUpEndsTheLines() async throws {
    let made = try MadeUpSocket { _ in nil }
    let lines = try await lines(to: made)
    try await lines.send("a")
    await #expect(throws: (any Error).self) { try await lines.next() }
}

/// What the link says first, once forged answered its hello with `answer`,
/// in which ID is the call's own.
private func first(_ answer: String) async throws -> LinkState? {
    let made = try MadeUpSocket { line in
        let call = try? JSONSerialization.jsonObject(with: Data(line.utf8)) as? [String: Any]
        let id = (call?["id"]).map { "\($0)" } ?? "null"
        return Data((answer.replacing("ID", with: id) + "\n").utf8)
    }
    let link = LocalLink(socket: made.path, client: "forge-mac/test", mac: "This Mac")
    defer { link.close() }
    link.connect()
    return await link.states.first { $0 != .connecting }
}

@Test(.timeLimit(.minutes(1))) func itsOpenOnceForgedSaidHello() async throws {
    let state = try await first(
        #"{"jsonrpc":"2.0","id":ID,"result":{"daemon_version":"1","protocol":38,"min_protocol":38}}"#)
    #expect(state == .open(Hello(mac: "This Mac")))
}

/// Trying again would be refused again, so it says who needs an update.
@Test(.timeLimit(.minutes(1))) func anotherVersionAsksForAnUpdate() async throws {
    let state = try await first(
        #"{"jsonrpc":"2.0","id":ID,"error":{"code":\#(RpcError.versionMismatch),"message":"update the client"}}"#)
    #expect(state == .closed(.update(.app, words: "update the client")))
}

/// A Mac app of another version than forged's couldn't read a thing.
@Test func theVersionIsForgedsOwn() throws {
    let source = try Repository.text("crates/forge-proto/src/lib.rs")
    #expect(source.contains("pub const PROTOCOL_VERSION: u32 = \(LocalProtocol.version);"))
}
#endif
