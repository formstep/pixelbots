import ForgeDemo
import Foundation
import SwiftUI
import Synchronization
import Testing

@testable import ForgeLink
@testable import ForgeStore
@testable import ForgeUI

/// The phone's owner, who says no until a test has them say yes.
private final class StagedOwner: OwnerCheck {
    let hasPasscode: Bool
    let says = Mutex(false)

    init(hasPasscode: Bool = true) { self.hasPasscode = hasPasscode }

    func canTell() -> Bool { hasPasscode }
    func isOwner() async -> Bool { says.withLock(\.self) }
}

/// What stands over the app while it's locked or you aren't in it
/// (docs/spec-ios.md §5.15, §9.3), and its switch.
@MainActor
@Suite(.serialized, .timeLimit(.minutes(5))) final class Covers {
    private static let settings = [Setting.dark, .light].map { setting in
        setting.with { $0.head = 2 * Stage.statusBar - Stage.bar }
    }
    private let none = Session(link: DemoLink(), clock: .demo())
    private let suite = "forge-cover-\(UUID().uuidString)"
    private let defaults: UserDefaults

    init() throws { defaults = try #require(UserDefaults(suiteName: suite)) }

    deinit { UserDefaults.standard.removePersistentDomain(forName: suite) }

    private func lock(_ owner: StagedOwner) -> AppLock {
        AppLock(owner, defaults: defaults) { .zero }
    }

    @Observable
    final class Phase {
        var now = ScenePhase.active
    }

    private struct InPhase: View {
        let phase: Phase
        let entry: Entry

        var body: some View { EntryView(entry: entry).environment(\.scenePhase, phase.now) }
    }

    /// Where the letter of the app's mark is drawn.
    private func mark(_ drawn: Drawn, _ setting: Setting) -> CGRect {
        let whole = CGRect(origin: .zero, size: setting.screen)
        return whole.insetBy(
            dx: whole.width / 2 - Fixed.markPixel * 6, dy: whole.height / 2 - Fixed.markPixel * 6)
    }

    @Test func aLockedAppShowsItsMarkAndTheWayInAndNothingElse() async throws {
        for setting in Self.settings {
            let owner = StagedOwner()
            let link = StagedLink()
            let entry = Entry(
                StagedKeeper(.mac(KeptMac(name: "studio-mac", number: 1, link: link))),
                clock: .demo(), lock: lock(owner))
            let phase = Phase()
            let stage = try await Stage(InPhase(phase: phase, entry: entry), of: none, setting)
            await entry.settled()
            try await stage.settle()
            #expect(entry.isLocked && link.calls.isEmpty)
            let heard = try await stage.heard()
            #expect(heard.map(\.label) == ["Pixelbots", "Unlock"])
            let button = try #require(heard.last)
            #expect(button.isOn && button.frame.height == Space.control)
            let locked = try stage.picture()
            try locked.keep("lock-\(setting.name)")

            // It was you: the factory is there.
            owner.says.withLock { $0 = true }
            button.press()
            await entry.settled()
            let session = try #require(entry.paired?.session)
            try await until { session.shown?.asks.value != nil }
            try await stage.settle()
            #expect(!entry.isCovered)
            #expect(try await stage.heard().contains { $0.role == "AXTabGroup" })

            // You look at the app switcher.
            phase.now = .inactive
            try await until { entry.isCovered }
            try await stage.settle()
            #expect(try await stage.heard().map(\.label) == ["Pixelbots"])
            let covered = try stage.picture()
            try covered.keep("cover-\(setting.name)")
            // The mark stands where it stood, and nothing else is seen.
            for drawn in [locked, covered] {
                #expect(drawn.has(.accentFill, in: mark(drawn, setting), setting.scheme))
            }
            let foot = CGRect(
                x: 0, y: button.frame.minY, width: setting.screen.width,
                height: setting.screen.height - button.frame.minY)
            #expect(covered.isOnly(.canvas, in: foot, setting.scheme))
            #expect(!locked.isOnly(.canvas, in: foot, setting.scheme))
        }
    }

    @Test func theSwitchStandsInSettingsAndNeedsAPasscode() async throws {
        let session = try await Demo().session
        for hasPasscode in [true, false] {
            let lock = lock(StagedOwner(hasPasscode: hasPasscode))
            for setting in [Setting.dark, .light] {
                let sheet = SettingsSheet(session: session).background(Paint.panel)
                    .environment(\.appLock, lock)
                let stage = try await Stage(sheet, of: none, setting)
                let heard = try await stage.heard()
                try stage.picture().keep(
                    "settings-\(hasPasscode ? "lock" : "no-passcode")-\(setting.name)")
                let labels = heard.map(\.label)
                // A factory's own settings are the Mac's.
                #expect(labels.contains("This phone") && !labels.contains("acme"), "\(labels)")
                // A Mac's switch has no name in its tree, so only its row is
                // here.
                let its = try #require(
                    heard.first { $0.label.hasPrefix("Face ID to open Pixelbots") }, "\(labels)")
                #expect(its.isOn == hasPasscode && lock.isOn == hasPasscode)
                let why = "Set a passcode on this phone to use this."
                #expect(labels.contains { $0.contains(why) } == !hasPasscode)
            }
        }
        // The Mac app and the made-up factory have no lock.
        let bare = try await Stage(SettingsSheet(session: session), of: none).heard()
        #expect(!bare.contains { $0.label.contains("Face ID") || $0.label == "This phone" })
        #expect(bare.contains { $0.label == "Nothing to set here. A factory's settings are on your Mac." })
    }
}
