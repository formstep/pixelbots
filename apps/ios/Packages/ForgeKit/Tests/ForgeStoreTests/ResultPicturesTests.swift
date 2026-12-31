import CryptoKit
import ForgeLink
import ForgeWire
import Foundation
import Synchronization
import Testing

@testable import ForgeStore

private final class ResultLink: Link {
    let states = AsyncStream<LinkState> { $0.finish() }
    let notes = AsyncStream<Note> { $0.finish() }
    private let replies: Mutex<[Data]>
    private let requests = Mutex<[PhoneResultPictureParams]>([])
    var asked: [PhoneResultPictureParams] { requests.withLock(\.self) }

    init(_ replies: [Data]) { self.replies = Mutex(replies) }
    func connect() {}
    func close() {}
    func call(_ method: ForgeWire.Method, _ params: Data) async throws -> Data {
        #expect(method == .resultPicture)
        let asked = try Wire.decode(PhoneResultPictureParams.self, from: params)
        requests.withLock { $0.append(asked) }
        return try replies.withLock {
            guard !$0.isEmpty else { throw LinkError.unreadable }
            return $0.removeFirst()
        }
    }
}

struct ResultPicturesTests {
    private let one = ResultPictureParams(factory: "acme", card: 83, side: .after)

    private func hash(_ bytes: Data) -> String {
        SHA256.hash(data: bytes).map { String(format: "%02x", $0) }.joined()
    }

    private func part(_ bytes: Data, offset: Int, total: Int, hash: String, mime: String = "image/png") throws -> Data {
        try JSONSerialization.data(withJSONObject: [
            "mime_type": mime, "offset": offset, "total": total, "sha256": hash,
            "data": bytes.base64EncodedString(),
        ])
    }

    @Test func aPhoneJoinsOnlyPiecesOfTheSamePicture() async throws {
        let bytes = Data(repeating: 7, count: ResultPictures.mostBytes)
        let hash = hash(bytes)
        var replies = [Data]()
        for offset in stride(from: 0, to: bytes.count, by: ResultPictures.pieceBytes) {
            let end = min(bytes.count, offset + ResultPictures.pieceBytes)
            replies.append(try part(bytes.subdata(in: offset..<end), offset: offset, total: bytes.count, hash: hash))
        }
        let link = ResultLink(replies)
        let picture = try await ResultPictures.read(one, over: link)
        #expect(picture.data == bytes && picture.mimeType == "image/png")
        #expect(link.asked.count == 11)
        #expect(link.asked.first?.sha256 == nil && link.asked.first?.offset == 0)
        #expect(link.asked.dropFirst().allSatisfy { $0.sha256 == hash && $0.factory == "acme" && $0.card == 83 && $0.side == .after })
    }

    @Test func aPhoneRefusesOutOfOrderEmptyOversizedAndMixedPieces() async throws {
        let first = Data(repeating: 7, count: ResultPictures.pieceBytes)
        let all = first + Data([8])
        let hash = hash(all)
        let right = try part(first, offset: 0, total: all.count, hash: hash)
        let invalid: [[Data]] = [
            [try part(Data(), offset: 0, total: 1, hash: hash)],
            [try part(Data([8]), offset: 1, total: 2, hash: hash)],
            [try part(first, offset: 0, total: ResultPictures.mostBytes + 1, hash: hash)],
            [try part(first, offset: 0, total: all.count, hash: hash, mime: "text/plain")],
            [right, try part(Data([8]), offset: first.count, total: all.count, hash: String(repeating: "0", count: 64))],
            [right, try part(Data([8]), offset: first.count, total: all.count, hash: hash, mime: "image/jpeg")],
            [right, try part(Data([8, 9]), offset: first.count, total: all.count + 1, hash: hash)],
            [right, try part(Data([9]), offset: first.count, total: all.count, hash: hash)],
        ]
        for replies in invalid {
            await #expect(throws: LinkError.unreadable) {
                try await ResultPictures.read(one, over: ResultLink(replies))
            }
        }
    }
}
