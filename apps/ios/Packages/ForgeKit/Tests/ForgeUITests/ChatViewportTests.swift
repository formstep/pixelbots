import SwiftUI
import Testing

@testable import ForgeUI

extension ChatScroll {
    fileprivate func laysOut(_ rows: [String]) { laysOut(ChatOrder(rows: rows)) }
}

@MainActor struct ChatViewportTests {
    @Test func partialRowsUseReadingOrderNotCallbackOrder() {
        let scroll = viewport()
        scroll.laysOut(["a", "b", "c"])
        scroll.measures("c", frame: frame(y: 160))
        scroll.measures("b", frame: frame(y: 120))
        scroll.measures("a", frame: frame(y: 80))
        #expect(scroll.firstVisible == VisibleRow(id: "a", startsAbove: true))
        // The row's trailing room just above the viewport doesn't make it
        // visible. The next complete row becomes the first.
        scroll.measures("a", frame: frame(y: 60))
        #expect(scroll.firstVisible == VisibleRow(id: "b"))
    }

    @Test func aRowThatReportsBeforeItsOrderIsKnownStillCounts() {
        let scroll = viewport(high: 300)
        scroll.measures("a", frame: frame(y: 100))
        #expect(scroll.firstVisible == nil)
        scroll.laysOut(["a"])
        #expect(scroll.firstVisible == VisibleRow(id: "a"))
        #expect(scroll.fits)
    }

    @Test func disappearingRowsAndLateFramesCannotRemainFirst() {
        let scroll = viewport()
        scroll.laysOut(["a", "b"])
        scroll.measures("a", frame: frame(y: 80))
        scroll.measures("b", frame: frame(y: 120))
        scroll.measures("a", frame: nil)
        #expect(scroll.firstVisible?.id == "b")
        scroll.laysOut(["b"])
        scroll.measures("a", frame: frame(y: 90))
        #expect(scroll.firstVisible?.id == "b", "a stale callback isn't a current row")
        scroll.measures("b", frame: nil)
        #expect(scroll.firstVisible == nil)
    }

    @Test func prependingHistoryRebuildsRankWithoutLosingTheVisibleAnchor() {
        let scroll = viewport()
        scroll.laysOut(["a", "b"])
        scroll.measures("b", frame: frame(y: 120))
        scroll.measures("a", frame: frame(y: 80))
        let older = (0..<10_000).map { "old\($0)" }
        scroll.laysOut(older + ["a", "b"])
        #expect(scroll.firstVisible == VisibleRow(id: "a", startsAbove: true))
        scroll.measures("old9999", frame: frame(y: 60))
        #expect(scroll.firstVisible?.id == "a", "an offscreen older row isn't visible")
        scroll.measures("old9999", frame: frame(y: 90))
        #expect(scroll.firstVisible?.id == "old9999")
        scroll.laysOut(["a", "b"])
        #expect(scroll.firstVisible?.id == "a", "removed history drops its tracked frames")
    }

    /// Actual native geometry from the Mac-drawn chat at AX3, 375 and
    /// 402. The viewport's measured frame already excludes both insets, and
    /// the rows are measured in the same coordinates.
    @Test(arguments: [
        (393.0, 236.0, 388.0, 228.0, 430.0),
        (375.0, 128.0, 363.0, 176.0, 309.5),
        (402.0, 170.0, 502.0, 202.0, 421.0),
    ])
    func nativeInsetsAreNotSubtractedFromTheViewportTwice(
        _ geometry: (width: CGFloat, top: CGFloat, height: CGFloat, bottom: CGFloat, row: CGFloat)
    ) {
        let scroll = ChatScroll()
        let (width, top, height, bottom, row) = geometry
        scroll.stands(ScrollGeometry(
            contentOffset: CGPoint(x: 0, y: 4_000), contentSize: CGSize(width: width, height: 9_000),
            contentInsets: EdgeInsets(top: top, leading: 0, bottom: bottom, trailing: 0),
            containerSize: CGSize(width: width, height: height)), startsAtTop: true)
        scroll.laysOut(["above", "visible", "below"])
        scroll.measures("visible", frame: frame(y: row))
        #expect(scroll.firstVisible == nil, "nothing is guessed before the viewport is measured")
        scroll.measures("visible", frame: nil)
        scroll.viewport(CGRect(x: 0, y: top, width: width, height: height))
        scroll.measures("above", frame: frame(y: top - 40))
        scroll.measures("below", frame: frame(y: top + height))
        #expect(scroll.firstVisible == nil)
        scroll.measures("visible", frame: frame(y: row))
        #expect(scroll.firstVisible == VisibleRow(id: "visible"))
        scroll.measures("above", frame: frame(y: top - 20))
        #expect(scroll.firstVisible == VisibleRow(id: "above", startsAbove: true))
        scroll.measures("above", frame: nil)
        scroll.measures("visible", frame: frame(y: top + height - 20))
        #expect(scroll.firstVisible?.id == "visible", "a partial last row remains in the viewport")
    }

    @Test func aMessageIsAtItsStartOnlyAtTheViewportsTop() {
        let scroll = viewport()
        scroll.laysOut(["a"])
        #expect(!scroll.isAtStart(of: "a"), "it isn't laid out")
        for (y, isAtStart) in [(99.0, false), (99.5, true), (100, true), (100.5, true), (101, false)] {
            scroll.measures("a", frame: frame(y: y))
            #expect(scroll.isAtStart(of: "a") == isAtStart, "\(y)")
        }
    }

    @Test func aJumpIsOverAtTheStartOrWhereTheChatEnds() {
        let scroll = viewport()
        scroll.laysOut(["a"])
        scroll.measures("a", frame: frame(y: 300))
        #expect(!scroll.hasArrived(at: "a"), "it can still go up")
        scroll.stands(geometry(high: 1_000, at: 500), startsAtTop: true)
        #expect(scroll.hasArrived(at: "a"), "the chat ends there")
        scroll.measures("a", frame: frame(y: 80))
        #expect(!scroll.hasArrived(at: "a"), "it can still go down")
        scroll.measures("a", frame: frame(y: 100))
        #expect(scroll.hasArrived(at: "a"))
        scroll.moves(.animating, in: geometry(high: 1_000, at: 500), startsAtTop: true)
        #expect(!scroll.hasArrived(at: "a"), "it only passes")
    }

    @Test func aChatFitsOnlyOnceAllItsRowsAreInView() {
        let scroll = viewport(high: 300)
        #expect(!scroll.fits, "the lines aren't there yet")
        scroll.laysOut(["a", "b"])
        #expect(!scroll.fits, "the geometry is of what stood there before")
        scroll.measures("a", frame: frame(y: 108))
        #expect(!scroll.fits)
        scroll.measures("b", frame: frame(y: 148))
        #expect(scroll.fits)
        scroll.measures("a", frame: frame(y: 60))
        #expect(!scroll.fits)
        scroll.measures("a", frame: frame(y: 108))
        scroll.stands(geometry(high: 501), startsAtTop: true)
        #expect(!scroll.fits)
    }

    @Test func theMessageUnderTheDayIsHeldWhenOlderOnesTakeTheDayAlong() {
        // Lower than a chat's first line rests, a card's head is over it.
        for (dayAt, isHeld) in [(80.0, true), (40, false), (108, true), (140, false)] {
            let scroll = viewport()
            scroll.browse()
            scroll.laysOut(ChatOrder(rows: ["day", "m51", "m52"], began: "m51"))
            scroll.measures("day", frame: frame(y: dayAt))
            scroll.measures("m51", frame: frame(y: dayAt + 40))
            let group = ChatAnchor.history("m52")
            scroll.laysOut(ChatOrder(
                rows: ["day", "m50", "m51", "m52"], groups: ["m51": group, "m52": group], began: "m50"))
            #expect((scroll.position.viewID(type: ChatAnchor.self) == group) == isHeld)
        }
    }

    /// Where it stood before they came: it may have moved by the time their
    /// order is known.
    @Test func whatStoodUnderTheDayIsHeldToThePoint() async {
        let scroll = viewport()
        let group = ChatAnchor.history("m52")
        scroll.browse()
        scroll.laysOut(ChatOrder(
            rows: ["day", "m51", "m52"], groups: ["m51": group, "m52": group], began: "m51"))
        scroll.measures("day", frame: frame(y: 90))
        scroll.measures("m51", frame: frame(y: 130))
        scroll.measures(group, frame: CGRect(x: 0, y: 130, width: 400, height: 80))
        await scroll.awaitsOlder()
        scroll.measures(group, frame: CGRect(x: 0, y: 5_000, width: 400, height: 80))
        scroll.laysOut(ChatOrder(
            rows: ["day", "m50", "m51", "m52"], groups: ["m51": group, "m52": group], began: "m50"))
        // 30 points under the viewport's top, of the 420 the group leaves.
        #expect(scroll.position == ScrollPosition(id: group, anchor: UnitPoint(x: 0.5, y: 30 / 420)))
    }

    @Test func aLaneThatGrowsWhileItSearchesLeavesWhatYouReadInItsPlace() {
        let scroll = viewport()
        let group = ChatAnchor.newest
        scroll.laysOut(ChatOrder(rows: ["a", "b"], groups: ["a": group, "b": group], began: "a"))
        scroll.measures("a", frame: frame(y: 80))
        scroll.measures(group, frame: CGRect(x: 0, y: 80, width: 400, height: 800))
        scroll.browse()
        scroll.viewport(CGRect(x: 0, y: 126, width: 400, height: 474))
        #expect(scroll.position == ScrollPosition(id: group, anchor: UnitPoint(x: 0.5, y: 46 / 326)))
    }

    @Test func theFadeUnderTheLaneGrowsWithWhatHasGoneOfTheMessage() {
        let scroll = viewport()
        scroll.laysOut(ChatOrder(rows: ["a", "a 1", "b"], later: ["a 1"]))
        let steps: [(CGFloat, CGFloat)] = [(110, 0), (100, 0), (96, 0.25), (92, 0.5), (84, 1), (0, 1)]
        for (y, faded) in steps {
            scroll.measures("a", frame: CGRect(x: 0, y: y, width: 400, height: 300))
            #expect(scroll.fadedUnderLane == faded, "\(y)")
        }
        // Its next piece starts right under the lane, and it's still gone on.
        scroll.measures("a", frame: CGRect(x: 0, y: -200, width: 400, height: 300))
        scroll.measures("a 1", frame: CGRect(x: 0, y: 100, width: 400, height: 100))
        #expect(scroll.fadedUnderLane == 1)
        // Only the room under it is left, which `b` ends.
        scroll.measures("a", frame: nil)
        scroll.measures("a 1", frame: CGRect(x: 0, y: 17, width: 400, height: 100))
        scroll.measures("b", frame: frame(y: 117))
        #expect(scroll.fadedUnderLane == 1)
        scroll.measures("a 1", frame: CGRect(x: 0, y: 16, width: 400, height: 100))
        scroll.measures("b", frame: frame(y: 116))
        #expect(scroll.fadedUnderLane == 0)
    }

    private func viewport(high: CGFloat = 1_000) -> ChatScroll {
        let scroll = ChatScroll()
        scroll.stands(geometry(high: high), startsAtTop: true)
        scroll.viewport(CGRect(x: 0, y: 100, width: 400, height: 500))
        return scroll
    }

    private func geometry(high: CGFloat, at y: CGFloat = 0) -> ScrollGeometry {
        ScrollGeometry(
            contentOffset: CGPoint(x: 0, y: y), contentSize: CGSize(width: 400, height: high),
            contentInsets: EdgeInsets(), containerSize: CGSize(width: 400, height: 500))
    }

    private func frame(y: CGFloat) -> CGRect {
        CGRect(x: 0, y: y, width: 400, height: 40)
    }
}
