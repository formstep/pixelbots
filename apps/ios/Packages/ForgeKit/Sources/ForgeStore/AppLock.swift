import ForgeLink
import Foundation
import Observation

/// Whether the app asks who you are before it shows anything
/// (docs/spec-ios.md §5.15): when it's started, and when you were away for
/// more than a minute.
@MainActor @Observable
public final class AppLock {
    /// Whether your phone has a passcode. Without one nothing can be locked.
    public private(set) var canLock: Bool
    /// The switch as you left it, on until you turn it off.
    private var isWanted: Bool
    /// Whether nobody has shown yet that they're the owner.
    private var isDue = true
    @ObservationIgnored private var leftAt: Duration?

    @ObservationIgnored private let owner: any OwnerCheck
    @ObservationIgnored private let defaults: UserDefaults
    @ObservationIgnored private let uptime: () -> Duration

    private static let key = "lock.isOn"
    private static let minute: Duration = .seconds(60)

    public convenience init(_ owner: any OwnerCheck) {
        // It goes on while the phone sleeps, and can't be set back.
        let start = ContinuousClock.now
        self.init(owner, defaults: .standard) { start.duration(to: .now) }
    }

    init(_ owner: any OwnerCheck, defaults: UserDefaults, uptime: @escaping () -> Duration) {
        (self.owner, self.defaults, self.uptime) = (owner, defaults, uptime)
        canLock = owner.canTell()
        isWanted = defaults.object(forKey: Self.key) as? Bool ?? true
    }

    /// "Face ID to open Pixelbots", in Settings.
    public var isOn: Bool {
        get { isWanted && canLock }
        set {
            guard canLock, newValue != isOn else { return }
            // It locks from the next time on: you're in.
            if newValue { isDue = false }
            isWanted = newValue
            defaults.set(newValue, forKey: Self.key)
        }
    }

    var isLocked: Bool { isOn && isDue }

    func left() { leftAt = leftAt ?? uptime() }

    func cameBack() {
        canLock = owner.canTell()
        if let leftAt, uptime() - leftAt > Self.minute { isDue = true }
        leftAt = nil
    }

    /// The owner is there.
    func opens() { isDue = false }

    func isOwner() async -> Bool { await owner.isOwner() }
}
