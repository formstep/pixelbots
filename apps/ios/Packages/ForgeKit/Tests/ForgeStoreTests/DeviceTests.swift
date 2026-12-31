import Foundation
import Testing

@testable import ForgeLink
@testable import ForgeStore

/// The sentences written for the phone, on a Mac.
@Suite struct DeviceTests {
    private static let ends: [PairingEnd] = [
        .badCode, .refused, .notConfirmed, .ranOut, .relayAway("relay.example"), .offline,
        .tooMany, .noAnswer, .unreadable, .faceIDOff, .notKept, .left,
    ]

    @Test func noneSpeaksOfAPhoneOrOfYourMac() throws {
        for device in [Device.here, .away] {
            for end in Self.ends {
                // The command is called so on every Mac.
                let words = try #require(end.words(on: device))
                    .replacing("`forge phone pair`", with: "")
                for word in ["phone", "Face ID", "your Mac", "Your Mac", "iOS"] {
                    #expect(!words.contains(word), "\(end): \(words)")
                }
            }
            for why in [Why.macAway, .relayAway, .offline, .tooMany] {
                let reach = try #require(Reach(why, at: .now, stoodAt: .now))
                let words = reach.head(on: device) + reach.words(in: .current, on: device)
                #expect(!words.contains("phone") && !words.contains("our Mac"), "\(words)")
            }
        }
    }

    @Test func thePhonesStayAsTheyAre() throws {
        for end in Self.ends { #expect(end.words(on: .phone) == end.words) }
        let reach = try #require(Reach(.offline, at: .now, stoodAt: nil))
        #expect(reach.head(on: .phone) == "This phone is offline")
    }

    @Test func aForgeOnThisMacSaysHowItStarts() throws {
        let reach = try #require(Reach(.macAway, at: .now, stoodAt: nil))
        #expect(reach.head(on: .here) == "Forge isn't running")
        #expect(reach.words(in: .current, on: .here) == "Run forge in a terminal to start it.")
        #expect(reach.words(in: .current, on: .here, canStart: true).isEmpty)
        #expect(reach.head(on: .away) == "The Mac that runs Forge isn't connected")
    }

    /// What forged or a bot wrote is never changed.
    @Test func forgedsWordsStayAsTheyAre() {
        let words = "no such file: /Users/a/your Mac/notes"
        #expect(Device.away.said(failure: words) == words)
        #expect(
            Device.away.said(failure: "Your Mac didn't answer.")
                == "The Mac that runs Forge didn't answer.")
    }
}
