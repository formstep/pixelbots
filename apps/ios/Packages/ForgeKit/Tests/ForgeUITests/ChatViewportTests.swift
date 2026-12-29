import SwiftUI
import Testing

@testable import ForgeUI

@MainActor struct ChatViewportTests {
    @Test func partialRowsUseReadingOrderNotCallbackOrder() {
        let scroll = viewport()
        scroll.laysOut(["a", "b", "c"])
        scroll.measures("c", frame: frame(y: 160))
        scroll.measures("b", frame: frame(y: 120))
        scroll.measures("a", frame: frame(y: 80))
        #expect(scroll.firstVisible == "a")
        #expect(scroll.startsAbove)
        // The row's trailing room just above the viewport doesn't make it
        // visible. The next complete row becomes the first.
        scroll.measures("a", frame: frame(y: 60))
        #expect(scroll.firstVisible == "b")
        #expect(!scroll.startsAbove)
    }

    @Test func disappearingRowsAndLateFramesCannotRemainFirst() {
        let scroll = viewport()
        scroll.laysOut(["a", "b"])
        scroll.measures("a", frame: frame(y: 80))
        scroll.measures("b", frame: frame(y: 120))
        scroll.measures("a", frame: nil)
        #expect(scroll.firstVisible == "b")
        scroll.laysOut(["b"])
        scroll.measures("a", frame: frame(y: 90))
        #expect(scroll.firstVisible == "b", "a stale callback isn't a current row")
        scroll.measures("b", frame: nil)
        #expect(scroll.firstVisible == nil)
        #expect(!scroll.startsAbove)
    }

    @Test func prependingHistoryRebuildsRankWithoutLosingTheVisibleAnchor() {
        let scroll = viewport()
        scroll.laysOut(["a", "b"])
        scroll.measures("b", frame: frame(y: 120))
        scroll.measures("a", frame: frame(y: 80))
        let older = (0..<10_000).map { "old\($0)" }
        scroll.laysOut(older + ["a", "b"])
        #expect(scroll.firstVisible == "a")
        #expect(scroll.startsAbove)
        scroll.measures("old9999", frame: frame(y: 60))
        #expect(scroll.firstVisible == "a", "an offscreen older row isn't visible")
        scroll.measures("old9999", frame: frame(y: 90))
        #expect(scroll.firstVisible == "old9999")
        scroll.laysOut(["a", "b"])
        #expect(scroll.firstVisible == "a", "removed history drops its tracked frames")
    }

    /// Actual native geometry from the Mac-drawn chat at AX3, 375 and
    /// 402. containerSize already excludes both insets. The reader measures
    /// rows and viewport in the same global coordinates, matching heard frames.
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
        scroll.measures("above", frame: frame(y: top - 40))
        scroll.measures("below", frame: frame(y: top + height))
        #expect(scroll.firstVisible == nil)
        scroll.measures("visible", frame: frame(y: row))
        #expect(scroll.firstVisible == "visible")
        #expect(!scroll.startsAbove)
        scroll.measures("above", frame: frame(y: top - 20))
        #expect(scroll.firstVisible == "above")
        #expect(scroll.startsAbove)
        scroll.measures("above", frame: nil)
        scroll.measures("visible", frame: frame(y: top + height - 20))
        #expect(scroll.firstVisible == "visible", "a partial last row remains in the viewport")
    }

    private func viewport() -> ChatScroll {
        let scroll = ChatScroll()
        scroll.stands(ScrollGeometry(
            contentOffset: .zero, contentSize: CGSize(width: 400, height: 1_000),
            contentInsets: EdgeInsets(top: 100, leading: 0, bottom: 50, trailing: 0),
            containerSize: CGSize(width: 400, height: 500)), startsAtTop: true)
        return scroll
    }

    private func frame(y: CGFloat) -> CGRect {
        CGRect(x: 0, y: y, width: 400, height: 40)
    }
}
