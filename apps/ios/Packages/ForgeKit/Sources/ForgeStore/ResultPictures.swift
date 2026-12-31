import CryptoKit
import ForgeLink
import ForgeWire
import Foundation

/// Reads one result picture, without ever asking for a path or attachment.
/// A phone joins bounded pieces only if they are all of the same picture.
enum ResultPictures {
    static let pieceBytes = 192 * 1_024
    static let mostBytes = 2 * 1_024 * 1_024

    static func read(_ one: ResultPictureParams, over link: any Link) async throws -> PictureData {
        if let desk = link as? any DeskLink {
            return try await desk.call(ForgeWire.Method.resultPicture, one)
        }
        var params = PhoneResultPictureParams(factory: one.factory, card: one.card, side: one.side)
        var bytes = Data()
        var first: ResultPicturePiece?
        while true {
            try Task.checkCancellation()
            let part: ResultPicturePiece = try await link.call(Method.resultPicture, params)
            guard part.total > 0, part.total <= mostBytes, part.offset == bytes.count,
                part.offset < part.total,
                part.data.count == min(pieceBytes, part.total - part.offset),
                ["image/png", "image/jpeg"].contains(part.mimeType),
                part.sha256.count == 64,
                part.sha256.allSatisfy({ "0123456789abcdef".contains($0) })
            else { throw LinkError.unreadable }
            if let first {
                guard part.total == first.total, part.mimeType == first.mimeType,
                    part.sha256 == first.sha256 else { throw LinkError.unreadable }
            } else {
                first = part
            }
            bytes.append(part.data)
            if bytes.count == part.total {
                let hash = SHA256.hash(data: bytes).map { String(format: "%02x", $0) }.joined()
                guard hash == part.sha256 else { throw LinkError.unreadable }
                return PictureData(mimeType: part.mimeType, data: bytes)
            }
            params.offset = bytes.count
            params.sha256 = part.sha256
        }
    }
}
