import XCTest

/// Under a finger, which a Mac's tests don't have.
@MainActor final class OlderUI: XCTestCase {
    override func setUp() { continueAfterFailure = true }

    /// It's held down while they come.
    func testAFingerThatRests() { drags("rests", wait: 1_500, holds: 3) }
    /// It drags on while they come.
    func testAFingerThatMoves() { drags("moves", wait: 100, holds: 0.2) }
    /// It let go, and the chat runs on.
    func testAFlick() {
        for isMixed in [false, true] {
            let app = launch(isMixed, wait: 150)
            for _ in 0..<(isMixed ? 20 : 8) { app.swipeDown(velocity: .fast) }
            expect(app, "flick, mixed \(isMixed)")
        }
    }
    /// It let go, and all is still once they come.
    func testNoFinger() { drags("still", wait: 3_000, holds: 0) }

    private func drags(_ name: String, wait: Int, holds: TimeInterval) {
        for isMixed in [false, true] {
            let app = launch(isMixed, wait: wait)
            // The first messages a chat has are some screens high.
            for _ in 0..<(isMixed ? 10 : 2) { app.swipeDown(velocity: .fast) }
            for _ in 0..<(isMixed ? 6 : 4) {
                let top = app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.3))
                let foot = app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.7))
                top.press(
                    forDuration: 0.05, thenDragTo: foot, withVelocity: 500, thenHoldForDuration: holds)
            }
            sleep(UInt32(wait / 1_000 + 1))
            expect(app, "\(name), mixed \(isMixed)")
        }
    }

    private func launch(_ isMixed: Bool, wait: Int) -> XCUIApplication {
        let app = XCUIApplication()
        app.launchEnvironment = ["MIXED": isMixed ? "1" : "0", "WAIT": "\(wait)"]
        app.launch()
        XCTAssertTrue(app.staticTexts["Message 600."].waitForExistence(timeout: 10))
        return app
    }

    private func expect(_ app: XCUIApplication, _ name: String) {
        sleep(1)
        let seen = app.descendants(matching: .any)["seen"].firstMatch.label
        print("\(name): \(seen)")
        let sums = seen.prefix { $0 != "\n" }
        let numbers = sums.split(separator: " ").compactMap { Int($0) }
        guard numbers.count == 5 else { return XCTFail("\(name): \(seen)") }
        XCTAssertGreaterThan(numbers[0], 0, "\(name): no page came")
        XCTAssertLessThanOrEqual(numbers[1], 1, "\(name): it left its place, or the finger")
        XCTAssertEqual(numbers[2], 0, "\(name): what was read is gone")
        // One may come as a finger begins to drag, before SwiftUI tells of it,
        // and is in place then. One that comes later loses it, as seen above.
        XCTAssertEqual(numbers[4], 0, "\(name): a page came while the chat ran on")
        XCTAssertFalse(seen.contains("unfinished"), "\(name): a page wasn't followed to its end")
        app.terminate()
    }
}
