import XCTest

/// That what `OlderUI` goes by can fail, and doesn't for what was seen to be
/// right.
final class KeptPlaceTests: XCTestCase {
    /// Three runs in the Simulator, in which the finger began to drag in the
    /// frame the page came: read moved, finger.
    func testOneLookBehindTheFingerIsInPlace() {
        let runs: [[(CGFloat, CGFloat)]] = [
            [(0, 0), (0, 23), (23, 46), (46, 70), (70, 94), (94, 116)],
            [(0, 0), (23, 46), (46, 46), (94, 94), (94, 137), (137, 137)],
            [(0, 21), (21, 43), (43, 67), (67, 114), (114, 114), (114, 158)],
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
        XCTAssertEqual(kept([(0, 0), (0, 20), (0, 40)], then: []).most, 20)
    }

    func testAJumpUnderTheFingerIsSeen() {
        let page = kept([(0, 0), (0, 20), (-280, 40), (-260, 60)], then: [])
        XCTAssertEqual(page.most, 300, "\(page.story)")
    }

    func testItEndsWhereTheFingerLeftIt() {
        // The look in which the finger leaves may be one behind, the next not.
        XCTAssertEqual(kept([(0, 0), (0, 20)], then: [(20, 40), (40, 40)]).most, 0)
        let short = kept([(0, 0), (0, 20)], then: [(20, 40), (20, 40)])
        XCTAssertEqual(short.most, 20)
        XCTAssertTrue(short.isOver)
    }

    func testAFlickIsFollowedUntilItRunsOn() {
        var page = kept([(0, 0), (0, 40), (40, 80)], then: [])
        page.sees(look(150, 90, .runsOn))
        XCTAssertTrue(page.isOver)
        XCTAssertEqual(page.most, 0, "\(page.story)")
    }

    func testAtRestNothingMoves() {
        XCTAssertEqual(kept([], then: [(-100, 0), (0, 0), (0, 0), (0, 0)]).most, 0)
        let moved = kept([], then: [(0, 0), (0, 0), (5, 0), (5, 0)])
        XCTAssertEqual(moved.most, 5)
        XCTAssertTrue(moved.isOver)
    }

    /// The finger's way before the page doesn't count.
    func testAPageUnderTheFingerIsToldAndMeasured() {
        var page = KeptPlace(after: look(0, 100, .dragged), isUnderFinger: true)
        page.sees(look(0, 120, .dragged))
        page.sees(look(-300, 140, .dragged))
        XCTAssertTrue(page.isUnderFinger)
        XCTAssertEqual(page.most, 320, "\(page.story)")
    }

    func testWhatIsGoneIsLost() {
        var page = KeptPlace(after: look(0, 0, .still), isUnderFinger: false)
        for _ in 0..<4 { page.sees(KeptPlace.Look(places: ["Message 9.": 100])) }
        XCTAssertTrue(page.isLost)
    }

    /// A page that came at rest, then what was seen while a finger dragged,
    /// and once it had left or where none came.
    private func kept(
        _ dragged: [(CGFloat, CGFloat)], then still: [(CGFloat, CGFloat)]
    ) -> KeptPlace {
        var page = KeptPlace(after: look(0, 0, .still), isUnderFinger: false)
        for (moved, finger) in dragged { page.sees(look(moved, finger, .dragged)) }
        for (moved, finger) in still { page.sees(look(moved, finger, .still)) }
        return page
    }

    private func look(_ moved: CGFloat, _ finger: CGFloat, _ motion: KeptPlace.Motion) -> KeptPlace.Look {
        KeptPlace.Look(places: ["Message 1.": 200 + moved], finger: finger, motion: motion)
    }
}
