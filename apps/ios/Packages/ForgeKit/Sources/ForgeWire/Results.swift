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
    /// The existing local result.list window, until project pagination exists.
    public static let maximum = 200

    public var factory: String
    public var limit: Int

    public init(factory: String, limit: Int) { (self.factory, self.limit) = (factory, limit) }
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

/// A PNG or a JPEG.
public struct PictureData: Decodable, Hashable, Sendable {
    public var mimeType: String
    public var data: Data
}
