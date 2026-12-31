#if os(macOS)
import CoreImage
import ForgeDemo
import ForgeText
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI
@testable import ForgeWire

/// Phones in the Mac app's settings, and the sheet that lets one in.
@MainActor
@Suite(.serialized, .timeLimit(.minutes(2))) struct DeskPhonePages {
    private static let window = Setting(
        name: "desk", screen: CGSize(width: 1_000, height: 900), foot: 0, head: 0)

    @Test func settingsListWhoFollowsThisForge() async throws {
        let demo = try await Demo()
        let stage = try await Stage(
            DeskSettings(session: demo.session, store: demo.store).environment(\.isDesk, true),
            of: demo.session, Self.window)
        try await until { demo.store.shelf.phones.value != nil }
        try await stage.settle()
        try await stage.scroll()
        let heard = try await stage.heard().map(\.label)
        #expect(heard.contains { $0.contains("Kim's iPhone") })
        #expect(heard.contains { $0.contains("Laptop") })
        #expect(heard.filter { $0 == "Remove…" }.count == 2)
        #expect(!heard.contains { $0.contains("relay") }, "a connection that's there isn't said")
        try stage.picture().keep("desk-phones")
    }

    @Test func theDigitsWaitForYourYes() async throws {
        let demo = try await Demo()
        let (scans, scan) = AsyncStream.makeStream(of: Void.self)
        let link = DemoLink(hasPast: true) { for await _ in scans { break } }
        let door = PhoneDoor(link, relay: "relay.example")
        let stage = try await Stage(
            DeskDoor(door: door) {}.environment(\.isDesk, true), of: demo.session, Self.window)
        try await until { if case .shows = door.stage { true } else { false } }
        try await stage.settle()
        #expect(try await stage.heard().contains { $0.label == "A code to scan" })
        #expect(try await !stage.heard().contains { $0.label.contains("FORGE1") })
        try stage.picture().keep("desk-door-code")
        scan.yield()
        try await until { if case .asks = door.stage { true } else { false } }
        try await Task.sleep(for: Desk.rest * 2)
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label == "4 8 2, 9 1 3" })
        #expect(heard.contains { $0.label == "Another iPhone asks to be let in." })
        try stage.picture().keep("desk-door-digits")
        try #require(heard.first { $0.label == "Yes, let it in" }).press()
        await door.settled()
        #expect(door.stage == .paired(PairAsks(name: "Another iPhone", digits: "482913")))
    }

    /// A phone's camera reads back what was drawn.
    @Test func theCodeCanBeScanned() throws {
        let code =
            "FORGE1:AAAQEAYEAUDAOCAJBIFQYDIOB5NHU6GMUSQPIIGZXRRLWZU4HQTVTY47OI6TVYINZPQPBAK2A7WNIEARCIJRIFIWC4MBSGQ3DQOR4HY7MZXXEZ3FFVZGK3DBPEXGK6DBNVYGYZJOO5XXE23FOJZS4ZDFOY"
        let drawn = try #require(CodePicture.drawn(code))
        let large = CIImage(cgImage: drawn).samplingNearest()
            .transformed(by: CGAffineTransform(scaleX: 6, y: 6))
        let reader = CIDetector(ofType: CIDetectorTypeQRCode, context: nil, options: nil)
        let read = reader?.features(in: large).compactMap { ($0 as? CIQRCodeFeature)?.messageString }
        #expect(read == [code])
    }

    @Test func whatIsWrongIsSaid() {
        let moment = Moment(.now, calendar: .current)
        var status = PhoneStatus(
            relay: "relay.example", connection: .init(state: .known(.away), sinceMs: moment.ms, why: "no DNS"),
            anotherMacMs: moment.ms,
            phones: [.init(number: 1, name: "Kim's iPhone", pairedMs: 0, seenMs: nil, isHere: false)],
            failed: [.init(number: 1, times: 9, lastMs: 0)],
            unfinished: [
                .init(what: .known(.file), number: 1, why: "read-only"),
                .init(what: .known(.relay), number: 1), .init(what: .known(.keys)),
                .init(what: .other("clock")),
            ])
        let said = PhoneWords.warnings(of: status, moment)
        #expect(said.count == 7)
        #expect(said[0].contains("no DNS") && said[2].contains("Kim's iPhone failed 9 times"))
        #expect(PhoneWords.seen(status.phones[0], moment) == "hasn't connected yet")
        status.phones[0].isHere = true
        #expect(PhoneWords.seen(status.phones[0], moment) == "here now")
    }
}
#endif
