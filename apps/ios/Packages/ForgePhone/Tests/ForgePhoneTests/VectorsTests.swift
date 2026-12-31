import Foundation
import Testing

@testable import ForgePhone

/// What forge-phone writes for given values, which its Rust tests read too
/// (docs/spec-ios.md §8.9).
private struct Vectors: Decodable {
    struct Code: Decodable {
        var text, place, mac, secret, relay, door: String
    }
    struct Refused: Decodable {
        var text, says: String
    }
    struct Digits: Decodable {
        var mac, connection, secret, digits: String
        var answer: String?
    }
    struct Answer: Decodable {
        var mac, factory, approval, answer, shown, message: String
        var requestId: String
    }

    var codes: [Code]
    var refused: [Refused]
    var digits: [Digits]
    var answers: [Answer]

    static func read() throws -> Vectors {
        // apps/ios/Packages/ForgePhone/Tests/ForgePhoneTests/VectorsTests.swift
        let root = (0..<7).reduce(URL(filePath: #filePath)) { url, _ in
            url.deletingLastPathComponent()
        }
        let file = root.appending(path: "crates/forge-phone/tests/vectors.json")
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return try decoder.decode(Vectors.self, from: Data(contentsOf: file))
    }
}

private func bytes(_ hex: String) throws -> Data {
    let digits = try hex.map { try #require($0.hexDigitValue) }
    return Data(stride(from: 0, to: digits.count, by: 2).map { UInt8(digits[$0] << 4 | digits[$0 + 1]) })
}

@Test func aPairingCodeSaysTheSameInSwift() throws {
    let vectors = try Vectors.read()
    #expect(!vectors.codes.isEmpty && !vectors.refused.isEmpty)
    for code in vectors.codes {
        let wanted = PairingCode(
            relay: code.relay, place: try bytes(code.place), mac: try bytes(code.mac),
            secret: try bytes(code.secret), door: try bytes(code.door))
        #expect(try parsePairingCode(text: code.text) == wanted)
        #expect(wanted.door.hex == code.door)
    }
    for code in vectors.refused {
        #expect(throws: PhoneError.BadCode(code.says)) { try parsePairingCode(text: code.text) }
    }
}

/// Of another version only by its number, never by the crate's words.
@Test func aPastedCodeIsReadOrToldApart() throws {
    let real = try #require(try Vectors.read().codes.first).text
    let code = PastedCode.code(try parsePairingCode(text: real))
    #expect(PastedCode(real) == code && PastedCode(" \(real)\n") == code)
    // As a terminal copies a long line. Nothing else in it is passed over.
    let broken = "\(real.prefix(40))\r\n  \(real.dropFirst(40).prefix(40))\n\t\(real.dropFirst(80))"
    #expect(PastedCode(broken) == code)
    #expect(PastedCode("FOR GE2:\nABC") == .newer)
    #expect(PastedCode("\(real.prefix(40))\u{200B}\(real.dropFirst(40))") == .none)
    #expect(PastedCode("\(real.prefix(40))-\(real.dropFirst(40))") == .none)
    for text in ["FORGE2:ABC", "FORGE10:", "FORGE01:ABC", " FORGE2:x\n"] {
        #expect(PastedCode(text) == .newer, "\(text)")
    }
    for text in [
        "", "FORGE", "FORGE1", "FORGE1:", "FORGE:", "forge2:ABC", "FORGEX:", "xFORGE2:ABC",
        String(real.dropLast(4)), real + "A", "\(real) \(real)", "https://example.com",
    ] {
        #expect(PastedCode(text) == .none, "\(text)")
    }
}

/// What else a camera may have in view, one of each kind, and every code the
/// crate refuses (docs/spec-ios.md §5.1).
@Test func aScannedCodeThatIsntForgesIsNoCode() throws {
    let keeper = PhoneKeeper(
        client: "test", open: { throw CancellationError() }, pairer: { Pairer($0, name: "", client: "") })
    for text in [
        "https://example.com/FORGE1:ABC", "WIFI:T:WPA;S:home;P:secret;;", "BEGIN:VCARD\nEND:VCARD",
        "otpauth://totp/x?secret=ABC", "tel:+4712345678", "4006381333931", "just words", "",
    ] {
        #expect(keeper.reading(of: text) == .none, "\(text)")
    }
    for refused in try Vectors.read().refused {
        #expect(keeper.reading(of: refused.text) != .code, "\(refused.says)")
    }
    #expect(keeper.reading(of: "FORGE2:ABC") == .newer)
}

@Test func theDigitsAndAnAnswersBytesAreTheSameInSwift() throws {
    let vectors = try Vectors.read()
    #expect(!vectors.digits.isEmpty && !vectors.answers.isEmpty)
    for pairing in vectors.digits {
        let digits = try pairingDigits(
            mac: bytes(pairing.mac), connectionKey: bytes(pairing.connection),
            answerKey: pairing.answer.map(bytes), secret: bytes(pairing.secret))
        #expect(digits == pairing.digits)
    }
    for signed in vectors.answers {
        let message = try answerMessage(
            mac: bytes(signed.mac), factory: signed.factory,
            approval: try #require(UInt64(signed.approval)),
            answer: signed.answer == "once" ? .once : .deny, shown: bytes(signed.shown),
            requestId: signed.requestId)
        #expect(message.hex == signed.message)
    }
}

@Test func aPairingCodesSecretIsNeverPrinted() throws {
    let code = try parsePairingCode(text: try #require(try Vectors.read().codes.first).text)
    var dumped = ""
    dump(code, to: &dumped)
    let way = Way(pairing: code)
    dump(way, to: &dumped)
    let pasted = PastedCode.code(code)
    dump(pasted, to: &dumped)
    for printed in [
        "\(code)", String(reflecting: code), "\(way)", String(reflecting: way), "\(pasted)",
        String(reflecting: pasted), dumped,
    ] {
        #expect(!printed.contains(code.secret.hex) && !printed.contains(code.door.hex))
        #expect(!printed.contains("secret"))
    }
}
