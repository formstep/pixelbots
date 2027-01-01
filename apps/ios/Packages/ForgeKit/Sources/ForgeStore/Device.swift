import ForgeLink
import Foundation

/// What the app runs on, for the few sentences of Forge's own that say so.
/// They're written for the phone.
public enum Device: Sendable {
    case phone
    /// A Mac with forged beside the app.
    case here
    /// A Mac whose Forge is on another one, paired as a phone is.
    case away

    /// One of Forge's own sentences. Never what a bot wrote, nor a command:
    /// those stay as they are.
    public func said(_ words: String) -> String {
        if self == .phone { return words }
        let mac = self == .here ? "Pixelbots" : "the Mac that runs Pixelbots"
        return
            words
            .replacing("from a phone", with: "from another Mac")
            .replacing("Face ID", with: "Touch ID")
            .replacing("This phone", with: "This Mac")
            .replacing("this phone", with: "this Mac")
            .replacing("Your Mac", with: mac.prefix(1).uppercased() + mac.dropFirst())
            .replacing("your Mac", with: mac)
    }

    /// Why a call failed. forged's own words stay as they are.
    public func said(failure words: String) -> String {
        FactoryStore.ownFailures.contains(words) ? said(words) : words
    }
}

extension Reach {
    public func head(on device: Device) -> String {
        if device == .here, kind == .macAway { return "Pixelbots isn't running" }
        return device.said(head)
    }

    /// `canStart` where a button beside them starts Forge.
    public func words(in calendar: Calendar, on device: Device, canStart: Bool = false) -> String {
        guard device == .here, kind == .macAway else { return words(in: calendar) }
        return [canStart ? nil : "Run forge in a terminal to start it.", age(in: calendar)]
            .compactMap(\.self).joined(separator: " ")
    }
}

extension PairingEnd {
    public func words(on device: Device) -> String? {
        switch (self, device) {
        case (.faceIDOff, .here), (.faceIDOff, .away):
            "This Mac doesn't let Pixelbots use Touch ID. Allow it in System Settings, then paste the code again."
        case (.left, .here), (.left, .away):
            device.said("Pairing stopped because this Mac went to sleep. Get a new code on your Mac.")
        // These name that Mac already, and its name here is long.
        case (.ranOut, .here), (.ranOut, .away):
            device.said("The code ran out, or your Mac went away. Get a new code there.")
        case (.noAnswer, .here), (.noAnswer, .away):
            device.said("Your Mac didn't answer. Get a new code there.")
        case (.unreadable, .here), (.unreadable, .away):
            device.said("This app can't read what your Mac answered. Get a new code there.")
        default: words.map { device.said($0) }
        }
    }
}
