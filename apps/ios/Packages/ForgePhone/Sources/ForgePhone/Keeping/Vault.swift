import Foundation

/// Where a phone keeps what lets it speak to a Mac: its keys in the Secure
/// Enclave, and the pairing in the Keychain. What's kept and deleted when is
/// decided by `Pairings`, so that it's tested without either.
protocol Vault: Sendable {
    /// Whether Face ID or Touch ID is set up, which an answer key needs.
    func hasBiometry() throws -> Bool
    func makeKey(_ use: KeyUse, tag: String) throws -> MadeKey
    /// Every key there is.
    func keys() throws -> [KeyName]
    func signer(_ name: KeyName) throws -> (any PhoneSigner)?
    func delete(_ name: KeyName) throws

    /// The account of every item.
    func accounts() throws -> [String]
    func item(_ account: String) throws -> Data?
    /// Writes a new item, or replaces the whole of the one that's there.
    func put(_ item: Data, at account: String) throws
    func remove(_ account: String) throws

    /// Deletes every item and every key. One that can't be deleted doesn't
    /// save the others, and is an error.
    func wipe() throws
}

/// What a key signs.
enum KeyUse: String, Sendable {
    case connection, answer

    /// The same for each key made for a place, also for the one that a new
    /// pairing with the same Mac makes beside the old.
    func tag(at place: Data) -> String { "forge.phone.\(place.hex).\(rawValue)" }
}

/// What finds one key and no other.
struct KeyName: Hashable, Sendable {
    var tag: String
    /// The Keychain's own for it, made from its public half.
    var label: Data
}

struct MadeKey: Sendable {
    var name: KeyName
    var signer: any PhoneSigner
}

/// Why a key or a pairing couldn't be kept, found or deleted.
public enum KeepError: Error, Hashable {
    /// iOS said no, with its number for why. A locked phone is one reason.
    /// `under` has the errors below that one, which often say more: the domain
    /// and number of each, and none of their words.
    case refused(Int, under: String? = nil)
    /// A pairing is there, and this app can't read it.
    case unreadable
    /// The pairing's key is gone.
    case noKey
    /// These keys weren't just made for this Mac, or were deleted.
    case otherKeys

    init(refusal: NSError) {
        let under = Self.under(refusal)
        self = .refused(refusal.code, under: under.isEmpty ? nil : under.joined(separator: ", "))
    }

    private static func under(_ error: NSError) -> [String] {
        error.underlyingErrors.map { $0 as NSError }.flatMap {
            ["\($0.domain) \($0.code)"] + under($0)
        }
    }
}
