/// Why a pairing paired nobody (docs/spec-ios.md §5.1). The screens have the
/// words for each.
public enum PairingEnd: Error, Hashable, Sendable {
    /// The code is used up or wrong.
    case badCode
    /// Somebody said no on the Mac.
    case refused
    /// Nobody said anything on the Mac in time.
    case notConfirmed
    /// forged said no to something else, in its own words.
    case said(String)
    /// The code ran out, or the Mac went away.
    case ranOut
    /// Whoever answers isn't the Mac that showed the code. Nothing was sent.
    case wrongMac
    /// Which end is too old, and forged's words for it.
    case update(Why.Side, words: String)
    /// The relay at this address can't be reached, or isn't one.
    case relayAway(String)
    case offline
    /// The relay has heard too much from here.
    case tooMany
    /// The Mac is there, and shook no hands in time.
    case noAnswer
    /// What the Mac said can't be read, or no safe connection came of it.
    case unreadable
    /// Face ID is turned off for this app in iOS's Settings, so the key that
    /// signs answers can't be made. Nothing was sent.
    case faceIDOff
    /// iOS made no key, or didn't keep the pairing.
    case notKept
    /// You left.
    case left
}
