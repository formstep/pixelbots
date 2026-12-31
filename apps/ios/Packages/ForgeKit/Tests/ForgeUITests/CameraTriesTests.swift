import Testing

@testable import ForgeUI

/// Starting the scanner's camera, by a clock of the test's own
/// (docs/spec-ios.md §5.1).
@Suite struct CameraTriesTests {
    private let began = ContinuousClock.now

    private func at(_ seconds: Double) -> ContinuousClock.Instant { began + .seconds(seconds) }

    /// Looks every 0.2 s, as the scanner does, with each start failing.
    private func fail(_ tries: inout CameraTries, from: Double, to: Double) {
        for tick in 0...Int(((to - from) * 5).rounded()) {
            let now = at(from + Double(tick) / 5)
            tries.look(.ready, at: now)
            if let attempt = tries.attempt { tries.failed(attempt, at: now) }
        }
    }

    @Test func itStartsAtOnce() throws {
        var tries = CameraTries(.ready, at: began)
        #expect(tries.camera == .starting)
        tries.started(try #require(tries.attempt), at: began)
        #expect(tries.camera == .on)
        tries.look(.ready, at: at(60))
        #expect(tries.camera == .on && tries.attempt != nil)
    }

    @Test func eachTryIsANewOneAndALateWordOfAnOldOneIsNothing() throws {
        var tries = CameraTries(.ready, at: began)
        let first = try #require(tries.attempt)
        tries.failed(first, at: began)
        #expect(tries.attempt == nil && tries.camera == .starting)
        tries.look(.ready, at: at(0.4))
        #expect(tries.attempt == nil, "not at once")
        tries.look(.ready, at: at(0.6))
        let second = try #require(tries.attempt)
        #expect(second != first)
        tries.started(first, at: at(0.6))
        #expect(tries.camera == .starting)
        tries.failed(first, at: at(0.6))
        #expect(tries.attempt == second)
        tries.started(second, at: at(0.7))
        #expect(tries.camera == .on)
    }

    @Test func itSaysSoAfterThreeSecondsAndTriesAgainWhenAsked() throws {
        var tries = CameraTries(.ready, at: began)
        fail(&tries, from: 0, to: 2.8)
        #expect(tries.camera == .starting)
        fail(&tries, from: 3, to: 10)
        #expect(tries.camera == .failed && tries.attempt == nil)
        tries.tryAgain(at: at(10))
        #expect(tries.camera == .retrying)
        fail(&tries, from: 10, to: 12.8)
        #expect(tries.camera == .retrying, "the words stay")
        fail(&tries, from: 13, to: 13.2)
        #expect(tries.camera == .failed)
        tries.tryAgain(at: at(20))
        tries.look(.ready, at: at(20))
        tries.started(try #require(tries.attempt), at: at(20.1))
        #expect(tries.camera == .on)
    }

    /// A start that never answers is one that failed.
    @Test func itDoesntWaitForever() {
        var tries = CameraTries(.ready, at: began)
        #expect(tries.attempt != nil)
        tries.look(.ready, at: at(3))
        #expect(tries.camera == .failed && tries.attempt == nil)
    }

    @Test func oneThatsAwayIsWaitedForAndNotStarted() {
        var tries = CameraTries(.notAsked, at: began)
        #expect(tries.camera == .asking)
        // You take your time to answer iOS.
        tries.look(.notAsked, at: at(60))
        tries.look(.away, at: at(61))
        #expect(tries.camera == .starting && tries.attempt == nil)
        tries.look(.ready, at: at(62))
        #expect(tries.attempt != nil)
        var gone = CameraTries(.away, at: began)
        gone.look(.away, at: at(3))
        #expect(gone.camera == .failed)
    }

    @Test func oneThatStopsIsStartedAgain() throws {
        var tries = CameraTries(.ready, at: began)
        tries.started(try #require(tries.attempt), at: began)
        tries.failed(try #require(tries.attempt), at: at(60))
        #expect(tries.camera == .starting)
        tries.look(.ready, at: at(60.6))
        #expect(tries.camera == .starting && tries.attempt != nil)
    }

    /// However late it came on, and however soon it stopped.
    @Test func oneThatCameLateAndSoonStopsHasThreeSecondsMore() throws {
        var tries = CameraTries(.ready, at: began)
        fail(&tries, from: 0, to: 2)
        tries.look(.ready, at: at(2.8))
        tries.started(try #require(tries.attempt), at: at(2.9))
        tries.failed(try #require(tries.attempt), at: at(4.5))
        tries.look(.ready, at: at(4.6))
        #expect(tries.camera == .starting)
        tries.look(.ready, at: at(5))
        #expect(tries.attempt != nil)
        tries.look(.ready, at: at(7.4))
        #expect(tries.camera == .starting && tries.attempt != nil, "it has time to start")
        tries.look(.ready, at: at(7.5))
        #expect(tries.camera == .failed)
    }

    /// The time it was on isn't time it was tried.
    @Test func oneThatStopsAgainIsTriedForWhatIsLeft() throws {
        var tries = CameraTries(.ready, at: began)
        tries.started(try #require(tries.attempt), at: began)
        tries.failed(try #require(tries.attempt), at: at(1))
        tries.look(.ready, at: at(1.5))
        tries.started(try #require(tries.attempt), at: at(1.5))
        tries.failed(try #require(tries.attempt), at: at(4.4))
        tries.look(.ready, at: at(4.9))
        #expect(tries.attempt != nil)
        tries.look(.ready, at: at(6.8))
        #expect(tries.camera == .starting)
        tries.look(.ready, at: at(7))
        #expect(tries.camera == .failed, "half a second was used before")
    }

    /// Otherwise it would flicker for ever and never say so.
    @Test func oneThatComesAndGoesGetsNoMoreTime() {
        var tries = CameraTries(.ready, at: began)
        for tick in 0...20 {
            let now = at(Double(tick) / 5)
            tries.look(.ready, at: now)
            guard let attempt = tries.attempt else { continue }
            tries.started(attempt, at: now)
            tries.failed(attempt, at: now)
        }
        #expect(tries.camera == .failed)
    }

    @Test func comingBackTriesAgainAndTheTimeAwayDoesntCount() {
        var tries = CameraTries(.ready, at: began)
        fail(&tries, from: 0, to: 1)
        tries.comeBack(at: at(60))
        tries.look(.ready, at: at(60))
        #expect(tries.camera == .starting && tries.attempt != nil)
        tries.look(.ready, at: at(63))
        #expect(tries.camera == .failed)
        tries.comeBack(at: at(90))
        tries.look(.ready, at: at(90))
        #expect(tries.camera == .retrying && tries.attempt != nil)
    }

    @Test func whatOnlySettingsOrNothingPutsRightIsntTried() {
        for (access, camera) in [(CameraAccess.refused, Camera.refused), (.none, .missing)] {
            var tries = CameraTries(access, at: began)
            tries.comeBack(at: at(1))
            tries.tryAgain(at: at(1))
            tries.look(access, at: at(1))
            #expect(tries.camera == camera && tries.attempt == nil && !camera.canTryAgain)
            // Allowed in Settings meanwhile.
            tries.look(.ready, at: at(9))
            #expect(tries.camera == .starting && tries.attempt != nil)
        }
    }
}
