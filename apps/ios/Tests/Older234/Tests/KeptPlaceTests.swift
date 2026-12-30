import XCTest

/// That what `OlderUI` goes by can fail, and doesn't for what was seen to be
/// right.
final class KeptPlaceTests: XCTestCase {
    /// Runs in the Simulator, in which the finger began to drag in the
    /// frame the page came: read moved, finger.
    func testOneLookBehindTheFingerIsInPlace() {
        let runs: [[(CGFloat, CGFloat)]] = [
            [(0, 0), (0, 23), (23, 46), (46, 70), (70, 94), (94, 116)],
            [(0, 0), (23, 46), (46, 46), (94, 94), (94, 137), (137, 137)],
            [(0, 21), (21, 43), (43, 67), (67, 114), (114, 114), (114, 158)],
            // The pan's first points moved only the finger, or were told late.
            [(0, 0), (0, 7), (0, 21), (21, 43), (43, 67), (67, 91)],
            [(0, -7), (23, 39), (70, 63), (70, 109), (116, 130), (137, 147)],
        ]
        for run in runs {
            let end = run.last?.1 ?? 0
            let page = kept(run, then: [(end, end), (end, end)])
            XCTAssertEqual(page.most, 0, "\(page.story)")
            XCTAssertTrue(page.isOver)
            XCTAssertFalse(page.isLost)
        }
    }

    func testTwoLooksBehindIsNot() {
        XCTAssertEqual(kept([(0, 0), (0, 20), (0, 40)], then: []).most, 10)
    }

    func testAJumpUnderTheFingerIsSeen() {
        let page = kept([(0, 0), (0, 20), (-280, 40), (-260, 60)], then: [])
        XCTAssertEqual(page.most, 290, "\(page.story)")
    }

    func testItEndsWhereTheFingerLeftIt() {
        // The look in which the finger leaves may be one behind, the next not.
        XCTAssertEqual(kept([(0, 0), (0, 20)], then: [(20, 40), (40, 40)]).most, 0)
        let short = kept([(0, 0), (0, 20)], then: [(20, 40), (20, 40)])
        XCTAssertEqual(short.most, 10)
        XCTAssertTrue(short.isOver)
    }

    func testAFlickIsFollowedUntilItRunsOn() {
        var page = kept([(0, 0), (0, 40), (40, 80)], then: [])
        page.sees(look(150, 90, .runsOn))
        XCTAssertTrue(page.isOver)
        XCTAssertEqual(page.most, 0, "\(page.story)")
    }

    /// Two runs in the Simulator: the finger left at 155, and the chat ran on
    /// for some 600 points more.
    func testWhatRunsOnFromTheFingerIsInPlace() {
        let runs: [[(CGFloat, CGFloat)]] = [
            [(0, 0), (46, 70), (70, 70), (70, 116), (116, 137), (137, 155), (154, 155)],
            [(0, 0), (23, 46), (46, 70), (70, 94), (94, 116), (116, 137), (137, 155), (155, 155)],
        ]
        for run in runs {
            var page = kept(run, then: [])
            for moved: CGFloat in [176, 197, 762] { page.sees(look(moved, 155, .runsOn)) }
            page.sees(KeptPlace.Look(finger: 155, motion: .runsOn))
            XCTAssertLessThanOrEqual(page.most, 1, "\(page.story)")
            XCTAssertTrue(page.isOver)
            XCTAssertFalse(page.isLost)
            XCTAssertEqual(page.story.suffix(2), ["176/155", "runs on"])
        }
    }

    func testAPageWhileTheChatRunsOnIsToldAsThat() {
        var page = KeptPlace(after: look(0, 155, .runsOn), came: .runsOn)
        for moved: CGFloat in [20, 40] { page.sees(look(moved, 155, .runsOn)) }
        XCTAssertEqual(page.came, .runsOn)
        XCTAssertTrue(page.isOver)
        XCTAssertEqual(page.story, ["20/0", "40/0", "runs on"])
    }

    func testAtRestNothingMoves() {
        XCTAssertEqual(kept([], then: [(-100, 0), (0, 0), (0, 0), (0, 0)]).most, 0)
        let moved = kept([], then: [(0, 0), (0, 0), (5, 0), (5, 0)])
        XCTAssertEqual(moved.most, 5)
        XCTAssertTrue(moved.isOver)
    }

    /// The finger's way before the page doesn't count.
    func testAPageUnderTheFingerIsToldAndMeasured() {
        var page = KeptPlace(after: look(0, 100, .dragged), came: .dragged)
        page.sees(look(0, 120, .dragged))
        page.sees(look(-300, 140, .dragged))
        XCTAssertEqual(page.came, .dragged)
        XCTAssertEqual(page.most, 310, "\(page.story)")
    }

    func testWhatIsGoneIsLost() {
        var page = KeptPlace(after: look(0, 0, .still), came: .still)
        for _ in 0..<4 { page.sees(KeptPlace.Look(places: ["Message 9.": 100])) }
        XCTAssertTrue(page.isLost)
    }

    /// A page that came at rest, then what was seen while a finger dragged,
    /// and once it had left or where none came.
    private func kept(
        _ dragged: [(CGFloat, CGFloat)], then still: [(CGFloat, CGFloat)]
    ) -> KeptPlace {
        var page = KeptPlace(after: look(0, 0, .still), came: .still)
        for (moved, finger) in dragged { page.sees(look(moved, finger, .dragged)) }
        for (moved, finger) in still { page.sees(look(moved, finger, .still)) }
        return page
    }

    private func look(_ moved: CGFloat, _ finger: CGFloat, _ motion: KeptPlace.Motion) -> KeptPlace.Look {
        KeptPlace.Look(places: ["Message 1.": 200 + moved], finger: finger, motion: motion)
    }
}
