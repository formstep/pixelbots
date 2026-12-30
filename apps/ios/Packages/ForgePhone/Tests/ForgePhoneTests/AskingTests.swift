import ForgeLink
import ForgeWire
import Foundation
import Testing

@testable import ForgePhone

private let code = PairingCode(
    relay: "relay.example", place: Data(repeating: 0xa1, count: 16),
    mac: Data(repeating: 7, count: 32), secret: Data(repeating: 5, count: 16),
    door: Data(repeating: 9, count: 16))

private func hello(door: String) -> Hello {
    Hello(mac: "studio", paired: Hello.Paired(number: 3, door: Secret(door)))
}

@Test func aPairedPhoneComesInByItsOwnDoor() throws {
    let door = "0123456789abcdef0123456789abcdef"
    let paired = try Asking.Paired(hello(door: door), by: code)
    #expect(paired.way == Way(relay: code.relay, place: code.place, door: Secret(door), mac: code.mac))
    #expect(paired.number == 3 && paired.mac == "studio")
}

@Test func anAnswerThatPairsNobodyIsRefused() {
    #expect(throws: LinkError.unreadable) { try Asking.Paired(Hello(mac: "studio"), by: code) }
}

private let noDoors: [String] = [
    "",
    String(repeating: "a", count: 31),
    String(repeating: "a", count: 33),
    String(repeating: "A", count: 32),
    String(repeating: "g", count: 32),
    String(repeating: "٣", count: 32),
    "0123456789abcdef0123456789abcdef\n",
]

/// It goes into a header, and is kept.
@Test(arguments: noDoors)
func aDoorThatIsNoneIsRefused(door: String) {
    #expect(throws: LinkError.unreadable) { try Asking.Paired(hello(door: door), by: code) }
}
