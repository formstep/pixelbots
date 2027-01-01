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
                let words = try #require(end.words(on: device))
                for word in ["phone", "Face ID", "your Mac", "Your Mac", "iOS", "terminal"] {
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

    /// The other Mac is named once in each, and its app has the code.
    @Test func aFailedPairingSaysWhereTheNextCodeIs() {
        let there = " Get a new code there."
        let onIt = "et a new code on the Mac that runs Pixelbots."
        let says: [(PairingEnd, String)] = [
            (.badCode, "That code is used up or wrong. G" + onIt),
            (.ranOut, "The code ran out, or the Mac that runs Pixelbots went away." + there),
            (.tooMany, "The relay had too many tries. Wait a minute, then g" + onIt),
            (.noAnswer, "The Mac that runs Pixelbots didn't answer." + there),
            (.unreadable, "This app can't read what the Mac that runs Pixelbots answered." + there),
            (.notKept, "This Mac couldn't save the pairing. G" + onIt),
            (.left, "Pairing stopped because this Mac went to sleep. G" + onIt),
        ]
        for (end, words) in says { #expect(end.words(on: .away) == words) }
    }

    @Test func thePhonesStayAsTheyAre() throws {
        for end in Self.ends { #expect(end.words(on: .phone) == end.words) }
        let reach = try #require(Reach(.offline, at: .now, stoodAt: nil))
        #expect(reach.head(on: .phone) == "This phone is offline")
    }

    @Test func aForgeOnThisMacSaysHowItStarts() throws {
        let reach = try #require(Reach(.macAway, at: .now, stoodAt: nil))
        #expect(reach.head(on: .here) == "Pixelbots isn't running")
        #expect(reach.words(in: .current, on: .here) == "Run forge in a terminal to start it.")
        #expect(reach.words(in: .current, on: .here, canStart: true).isEmpty)
        #expect(reach.head(on: .away) == "The Mac that runs Pixelbots isn't connected")
    }

    /// What forged or a bot wrote is never changed.
    @Test func forgedsWordsStayAsTheyAre() {
        let words = "no such file: /Users/a/your Mac/notes"
        #expect(Device.away.said(failure: words) == words)
        #expect(
            Device.away.said(failure: "Your Mac didn't answer.")
                == "The Mac that runs Pixelbots didn't answer.")
    }
}
