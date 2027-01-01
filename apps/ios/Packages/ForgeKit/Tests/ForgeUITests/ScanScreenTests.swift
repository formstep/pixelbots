import ForgeDemo
import SwiftUI
import Testing

@testable import ForgeLink
@testable import ForgeStore
@testable import ForgeUI

/// The scanner, drawn on a Mac, which looks through no camera
/// (docs/spec-ios.md §5.1; apps/ios/DESIGN.md, First run).
@MainActor
@Suite(.serialized, .timeLimit(.minutes(5))) struct ScanScreens {
    private static let point = "Point the camera at the code on your Mac."
    private static let refused =
        "Pixelbots may not use the camera. Paste the code, or allow the camera in Settings."
    private static let missing = "Pixelbots can't use the camera."
    private static let paste = "Paste the code instead"

    private let none = Session(link: DemoLink(), clock: .demo())

    /// What's heard, in dark and light alike.
    private func draw(
        _ name: String, _ camera: Camera, problem: String? = nil, ended: PairingEnd? = nil,
        paste: @escaping () -> Void = {}
    ) async throws -> [Stage.Heard] {
        var heard: [Stage.Heard] = []
        for setting in [Setting.dark, .light] {
            let screen = ScanScreen(camera: camera, problem: problem, ended: ended, paste: paste)
            let stage = try await Stage(screen, of: none, setting)
            heard = try await stage.heard()
            let drawn = try stage.picture()
            try drawn.keep("\(name)-\(setting.name)")
            let finder = try #require(heard.first).frame
            #expect(finder.size == CGSize(width: Fixed.finder, height: Fixed.finder))
            #expect(finder.minY == Stage.bar + Space.s + Space.xxl && finder.midX == 201)
            // Within its corners, where the canvas shows and is as light.
            let within = finder.insetBy(dx: Space.l, dy: Space.l)
            #expect(drawn.has(.onStage, in: within, setting.scheme) == camera.hasPicture)
            #expect(drawn.has(.canvas, in: finder, setting.scheme), "its corners are round")
            #expect(!drawn.hasMark(.accentFill, setting.scheme))
        }
        return heard
    }

    @Test func theFinderSaysWhereToPointIt() async throws {
        var pastes = 0
        // Nor is anything else said while it starts.
        for (name, camera) in [("asking", Camera.asking), ("on", .on), ("starting", .starting)] {
            let heard = try await draw("pair-scan-\(name)", camera) { pastes += 1 }
            #expect(heard.map(\.label) == ["Camera", Self.point, Self.paste])
            heard.last?.press()
        }
        #expect(pastes == 3)
    }

    @Test func withoutTheCameraPastingIsStillThere() async throws {
        let refused = try await draw("pair-camera-off", .refused)
        #expect(refused.map(\.label) == ["No camera", Self.refused, "Open Settings", Self.paste])
        // Neither Settings nor another try would help.
        let missing = try await draw("pair-camera-none", .missing)
        #expect(missing.map(\.label) == ["No camera", Self.missing, Self.paste])
        // Here it may, and nothing moves while it's tried.
        let failed = try await draw("pair-camera-missing", .failed)
        let retrying = try await draw("pair-camera-retrying", .retrying)
        for heard in [failed, retrying] {
            #expect(heard.map(\.label) == ["No camera", Self.missing, "Try again", Self.paste])
        }
        #expect(failed.map(\.frame) == retrying.map(\.frame))
        #expect(failed[2].isOn && !retrying[2].isOn)
    }

    /// How the camera of a test stands, as iOS would say it.
    @MainActor private final class Lens {
        var access = CameraAccess.ready
        var starts = false
        var tries = 0
    }

    /// The whole scanner, as it's opened.
    private func scanner(_ lens: Lens) async throws -> Stage {
        let door = CameraDoor { lens.access } ask: { lens.access = .away }
        let cover = ScanCover(ended: nil, tried: nil, door: door, read: { _ in .none }, pair: { _ in })
            .environment(\.scenePhase, .active)
            .environment(\.standInStarts) {
                lens.tries += 1
                return lens.starts
            }
        return try await Stage(cover, of: none, .dark)
    }

    private func says(_ stage: Stage, _ words: String) async throws -> Bool {
        try await stage.heard().contains { $0.label == words }
    }

    @Test func aStartThatFailedIsTriedAgainByItself() async throws {
        let lens = Lens()
        let stage = try await scanner(lens)
        try await until { lens.tries >= 2 }
        lens.starts = true
        let before = lens.tries
        try await until { lens.tries > before }
        try await Task.sleep(for: CameraTries.patience + .seconds(1))
        #expect(lens.tries == before + 1, "it's on")
        #expect(try await says(stage, Self.point))
    }

    @Test func aCameraThatDoesntStartCanBeTriedAgain() async throws {
        let lens = Lens()
        let stage = try await scanner(lens)
        try await Task.sleep(for: CameraTries.patience + .seconds(1))
        #expect(try await says(stage, Self.missing))
        let before = lens.tries
        try await Task.sleep(for: .seconds(1))
        #expect(lens.tries == before, "it stopped trying")
        lens.starts = true
        try #require(try await stage.heard().first { $0.label == "Try again" && $0.isOn }).press()
        try await until { lens.tries > before }
        try await stage.settle()
        #expect(try await says(stage, Self.point))
    }

    /// Just after you allowed it, it isn't there yet.
    @Test func aCameraYouJustAllowedIsWaitedFor() async throws {
        let lens = Lens()
        (lens.access, lens.starts) = (.notAsked, true)
        let stage = try await scanner(lens)
        try await until { lens.access == .away }
        try await Task.sleep(for: .seconds(1))
        #expect(lens.tries == 0)
        #expect(try await says(stage, Self.point))
        lens.access = .ready
        try await until { lens.tries == 1 }
    }

    @Test func aWrongCodeIsSaidInTheSentencesPlace() async throws {
        let words = "That isn't a Pixelbots pairing code."
        let heard = try await draw("pair-scan-wrong", .on, problem: words)
        #expect(heard.map(\.label) == ["Camera", words, Self.paste])
        // Without a picture there's no code in view.
        let gone = try await draw("pair-scan-wrong-off", .missing, problem: words)
        #expect(gone.map(\.label) == ["No camera", Self.missing, Self.paste])
    }

    @Test func aFailureStandsOverTheWayOn() async throws {
        let used = try await draw("pair-scan-failed", .on, ended: .badCode)
        #expect(
            used.map(\.label) == [
                "Camera", Self.point, "That code is used up or wrong. Get a new code on your Mac.",
                Self.paste,
            ])
        // Both are put right on one page.
        let off = try await draw("pair-scan-face-id-off", .refused, ended: .faceIDOff)
        #expect(off.filter { $0.label == "Open Settings" }.count == 1)
        #expect(off.count == 5)
    }

    @Test func theScannerComesAgainOnlyOnceItsGone() {
        var scanning = Scanning()
        scanning.open()
        #expect(scanning.isShown)
        // The code is taken, and the pairing fails before the scanner is gone.
        scanning.take("FORGE1:x")
        scanning.failed()
        #expect(!scanning.isShown)
        #expect(!scanning.wentAway(hasFailed: true) && scanning.isShown)
        #expect(scanning.tried == "FORGE1:x", "it may still be in view")
        // It fails after that.
        scanning.take("FORGE1:y")
        #expect(!scanning.wentAway(hasFailed: false) && !scanning.isShown)
        scanning.failed()
        #expect(scanning.isShown && scanning.tried == "FORGE1:y")
        // You close it, and it stays closed.
        scanning.isShown = false
        #expect(scanning.wentAway(hasFailed: true) && !scanning.isShown && scanning.tried == nil)
    }

    @Test func theCodeIsKeptNoLongerThanItsNeeded() {
        var scanning = Scanning()
        scanning.open()
        scanning.take("FORGE1:x")
        scanning.forget()
        #expect(scanning.tried == nil, "the pairing is over")
        scanning.take("FORGE1:x")
        scanning.open()
        #expect(scanning.tried == nil, "you asked for it, so any code is taken")
    }
}
