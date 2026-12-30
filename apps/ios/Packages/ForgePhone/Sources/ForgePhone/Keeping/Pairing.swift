import ForgeWire
import Foundation

/// What a phone keeps of the Mac it's paired with (docs/spec-ios.md §9.1).
public struct Pairing: Hashable, Sendable {
    public let way: Way
    /// The phone's number on the Mac.
    public let number: Int
    /// The Mac's name.
    public let mac: String
    /// What the phone called itself when it was paired.
    public let name: String
    public let day: Date

    let connectionKey: KeyName
    let answerKey: KeyName?

    /// Whether the phone can sign answers. Without Face ID or Touch ID it
    /// was paired without the key for it.
    public var hasAnswerKey: Bool { answerKey != nil }

    var keys: [KeyName] { [connectionKey] + (answerKey.map { [$0] } ?? []) }

    init(_ paired: Asking.Paired, keys: NewKeys, name: String, day: Date) {
        (way, number, mac) = (paired.way, paired.number, paired.mac)
        (self.name, self.day) = (name, day)
        (connectionKey, answerKey) = (keys.made.name, keys.madeForAnswers?.name)
    }
}

extension Pairing {
    private static let version = 1

    /// The item in the Keychain. It has the door, so it's written there alone.
    private struct Item: Codable {
        var version: Int
        var relay: String
        var place: Data
        var door: Secret
        var macKey: Data
        var number: Int
        var mac: String
        var name: String
        var day: Date
        var connectionLabel: Data
        var answerLabel: Data?
    }

    func item() throws -> Data {
        try JSONEncoder().encode(
            Item(
                version: Self.version, relay: way.relay, place: way.place, door: way.door,
                macKey: way.mac, number: number, mac: mac, name: name, day: day,
                connectionLabel: connectionKey.label, answerLabel: answerKey?.label))
    }

    /// Throws `KeepError.unreadable` for anything `item()` doesn't write.
    init(item: Data) throws {
        guard let item = try? JSONDecoder().decode(Item.self, from: item),
            item.version == Self.version, item.place.count == 16,
            item.macKey.count == 32, item.door.isDoor
        else { throw KeepError.unreadable }
        way = Way(relay: item.relay, place: item.place, door: item.door, mac: item.macKey)
        guard (try? way.request(as: "")) != nil else { throw KeepError.unreadable }
        (number, mac, name, day) = (item.number, item.mac, item.name, item.day)
        connectionKey = KeyName(
            tag: KeyUse.connection.tag(at: item.place), label: item.connectionLabel)
        answerKey = item.answerLabel.map {
            KeyName(tag: KeyUse.answer.tag(at: item.place), label: $0)
        }
    }
}

extension Secret {
    /// Whether it's a door as forged gives one: 16 bytes in lowercase hex.
    var isDoor: Bool { bare.wholeMatch(of: /[0-9a-f]{32}/) != nil }
}
