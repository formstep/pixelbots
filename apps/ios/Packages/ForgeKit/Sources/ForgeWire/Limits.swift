// How much of your subscriptions' limits is used, and what Forge does once
// one resets. Both are the whole Mac's, not a factory's.

/// What the Mac last read, of `usage.limits`. Asking is what makes it read again.
public struct UsageLimits: Decodable, Hashable, Sendable {
    /// Whoever's models bots run on: Claude alone for now.
    public var providers: [ProviderLimits]
}

public struct ProviderLimits: Decodable, Hashable, Sendable {
    /// `Claude`
    public var name: String
    /// None until something was read.
    public var read: LimitsRead?
    /// Why the latest try read nothing, in Forge's words. None if it did, or
    /// while the first is under way.
    public var unread: String?
}

public struct LimitsRead: Decodable, Hashable, Sendable {
    public var atMs: Int
    /// In the provider's order. Empty if it has none for you now.
    public var limits: [UsageLimit]
}

public struct UsageLimit: Decodable, Hashable, Sendable {
    /// `session`, `week`, `week, Fable`, or the words of one Forge doesn't
    /// know.
    public var name: String
    /// 100 or more when it's reached.
    public var percent: Int
    /// When it starts over, if that was said.
    public var resetsAtMs: Int?
}

/// Of the Mac's own settings, which `settings.get` gives a phone, the one that says what becomes of a run that
/// waits for a limit: it goes on by itself, or Forge asks you.
public struct MacSettings: Codable, Hashable, Sendable {
    public var goOnAfterLimit: Bool

    public init(goOnAfterLimit: Bool) { self.goOnAfterLimit = goOnAfterLimit }
}
