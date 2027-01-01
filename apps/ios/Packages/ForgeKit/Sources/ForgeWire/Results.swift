public import struct Foundation.Data

/// What a card's work came to, as its bot shows it: what's different now,
/// what it tried, and which pictures there are to ask for.
public struct ResultInfo: Decodable, Hashable, Sendable {
    public var card: Int
    public var title: String
    public var project: String
    public var bot: String
    public var run: Int
    public var words: String
    public var tried: [TriedInfo]
    /// Shown by a run that had read untrusted content.
    public var tainted: Bool
    public var atMs: Int
    /// Last entry into Done after this result, if the card is still there.
    /// Older factories omit it.
    public var doneAtMs: Int?
    public var pictures: [Word<PictureSide>]

    public func has(_ side: PictureSide) -> Bool { pictures.contains(.known(side)) }
}

/// Something the bot tried in the product itself, and whether it worked.
public struct TriedInfo: Decodable, Hashable, Sendable {
    public var words: String
    public var worked: Bool
}

public enum PictureSide: String, Codable, Sendable, CaseIterable {
    case before, after
}

/// For `result.list`.
public struct ResultsParams: Codable, Hashable, Sendable {
    /// The most results in one reply, on either connection.
    public static let maximum = 200

    public var factory: String
    public var limit: Int
    /// A project asks for `ResultPage`; absent keeps the legacy array reply.
    public var project: String?
    public var before: ResultCursor?

    public init(factory: String, limit: Int, project: String? = nil, before: ResultCursor? = nil) {
        (self.factory, self.limit) = (factory, limit)
        (self.project, self.before) = (project, before)
    }
}

/// An exclusive position in newest-first result order, including timestamp ties.
public struct ResultCursor: Codable, Hashable, Sendable {
    public var atMs: Int
    public var card: Int

    public init(atMs: Int, card: Int) { (self.atMs, self.card) = (atMs, card) }
}

/// A project's results visible to this connection. Total is independent of
/// the cursor and limit; next is nil when there are no more results.
public struct ResultPage: Decodable, Hashable, Sendable {
    public var results: [ResultInfo]
    public var total: Int
    public var next: ResultCursor?
}

/// For `result.picture`.
public struct ResultPictureParams: Codable, Hashable, Sendable {
    public var factory: String
    public var card: Int
    public var side: PictureSide

    public init(factory: String, card: Int, side: PictureSide) {
        (self.factory, self.card, self.side) = (factory, card, side)
    }
}

/// A phone's `result.picture`, whose reply is one bounded piece. The Mac's
/// socket keeps `ResultPictureParams` and a whole `PictureData` instead.
public struct PhoneResultPictureParams: Codable, Hashable, Sendable {
    public var factory: String
    public var card: Int
    public var side: PictureSide
    public var offset: Int
    public var sha256: String?

    public init(factory: String, card: Int, side: PictureSide, offset: Int = 0, sha256: String? = nil) {
        (self.factory, self.card, self.side) = (factory, card, side)
        (self.offset, self.sha256) = (offset, sha256)
    }
}

/// A piece of a result picture, not an attachment or a path on the Mac.
public struct ResultPicturePiece: Decodable, Hashable, Sendable {
    public var mimeType: String
    public var offset: Int
    public var total: Int
    public var sha256: String
    public var data: Data
}

/// A PNG or a JPEG.
public struct PictureData: Decodable, Hashable, Sendable {
    public var mimeType: String
    public var data: Data

    public init(mimeType: String, data: Data) { (self.mimeType, self.data) = (mimeType, data) }
}
