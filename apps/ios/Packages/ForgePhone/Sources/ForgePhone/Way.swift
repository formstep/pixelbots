import ForgeWire
import Foundation

/// Where a phone comes in, and whom it expects there.
public struct Way: Hashable, Sendable {
    /// The relay's address, as a pairing code has it.
    public var relay: String
    /// The Mac's place at the relay, 16 bytes.
    public var place: Data
    /// In hex.
    public var door: Secret
    /// The hash of the Mac's key, 32 bytes.
    public var mac: Data

    public init(relay: String, place: Data, door: Secret, mac: Data) {
        (self.relay, self.place, self.door, self.mac) = (relay, place, door, mac)
    }

    /// The way by the pairing door of a code.
    init(pairing code: PairingCode) {
        self.init(relay: code.relay, place: code.place, door: Secret(code.door.hex), mac: code.mac)
    }

    /// The request that opens the socket. The door is in a header, as an
    /// address is what a proxy writes down (docs/spec-relay.md §3.3). `client`
    /// is what the app calls itself, such as `forge-ios/0.1`.
    func request(as client: String) throws -> URLRequest {
        let wire = relayWire()
        let host = relay.prefix { $0 != ":" }
        // Without TLS only this machine is reached: a test's relay.
        let scheme = ["localhost", "127.0.0.1"].contains(host) ? "ws" : "wss"
        guard let url = URL(string: "\(scheme)://\(relay)\(wire.phonePath)"),
            url.host() == String(host), url.path() == wire.phonePath
        else { throw PhoneError.BadValue("not a relay's address") }
        var request = URLRequest(url: url, timeoutInterval: wire.handshakeWithin)
        request.setValue(place.hex, forHTTPHeaderField: wire.placeHeader)
        request.setValue(door.bare, forHTTPHeaderField: wire.doorHeader)
        request.setValue(client, forHTTPHeaderField: "User-Agent")
        return request
    }
}

extension Data {
    /// In lowercase, as the relay and forged want it.
    var hex: String {
        let digits = Array("0123456789abcdef")
        return String(flatMap { [digits[Int($0 >> 4)], digits[Int($0 & 15)]] })
    }

    /// None for what `hex` doesn't write.
    init?(hex: some StringProtocol) {
        let digits = Array(hex.utf8)
        guard digits.count.isMultiple(of: 2),
            digits.allSatisfy({ (0x30...0x39).contains($0) || (0x61...0x66).contains($0) })
        else { return nil }
        self.init()
        for at in stride(from: 0, to: digits.count, by: 2) {
            guard let byte = UInt8(String(decoding: digits[at..<(at + 2)], as: UTF8.self), radix: 16)
            else { return nil }
            append(byte)
        }
    }
}

/// UniFFI's own would print the secret, and the door made from it.
extension PairingCode: CustomStringConvertible, CustomDebugStringConvertible, CustomReflectable {
    public var description: String { "a pairing code for \(relay)" }
    public var debugDescription: String { description }
    public var customMirror: Mirror { Mirror(self, children: ["relay": relay]) }
}
