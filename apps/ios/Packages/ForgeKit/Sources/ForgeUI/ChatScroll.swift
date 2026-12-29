import Observation
import SwiftUI

/// Where one open chat stands. Following belongs to the reader, not to the
/// arrival of another piece of a reply.
@MainActor @Observable
final class ChatScroll {
    var position = ScrollPosition()
    private(set) var isAtEnd = true
    private(set) var isNearTop = false
    private(set) var faded: CGFloat = 0
    /// The first row of those laid out whole. Keep the same group while the
    /// chat is open, even when new rows arrive before or after it.
    var opensWith: ChatRow.ID?

    /// Until you scroll up, and again once you're back at the newest line.
    private(set) var follows = true
    private var isMoving = false
    /// An animated return is corrected only once it has stopped moving.
    private var isReturning = false

    /// Told at each step of a scroll, so it writes only what's new.
    func stands(_ now: ScrollGeometry, startsAtTop: Bool) {
        if faded != now.faded { faded = now.faded }
        if isAtEnd != now.isAtEnd { isAtEnd = now.isAtEnd }
        if isNearTop != now.isNearTop { isNearTop = now.isNearTop }
        // Rows not drawn yet have guessed heights. Correct only while the
        // reader follows, never while a finger or an animation moves them.
        if !isMoving, !isReturning { keepsEnd(now.offEnd, startsAtTop: startsAtTop) }
    }

    func moves(_ phase: ScrollPhase, in geometry: ScrollGeometry, startsAtTop: Bool) {
        isMoving = phase != .idle
        switch phase {
        case .interacting: follows = false
        case .idle:
            follows = follows || geometry.isAtEnd
            keepsEnd(geometry.offEnd, startsAtTop: startsAtTop)
        default: break
        }
    }

    /// At once, whatever else moves: an animated scroll while the chat
    /// opens has been seen to stop at the top and never report completion.
    private func keepsEnd(_ off: CGFloat, startsAtTop: Bool) {
        guard follows, !startsAtTop, abs(off) > 1 else { return }
        jumpToEnd()
    }

    private func jumpToEnd() {
        var atOnce = Transaction()
        atOnce.disablesAnimations = true
        withTransaction(atOnce) { position.scrollTo(edge: .bottom) }
    }

    func toEnd(isStill: Bool) {
        follows = true
        if isStill { return jumpToEnd() }
        isReturning = true
        // Removed, not merely complete: before that the scroll still moves,
        // and a jump has no effect.
        withAnimation(.default, completionCriteria: .removed) {
            position.scrollTo(edge: .bottom)
        } completion: {
            self.isReturning = false
            // The system ends up to three points short, and the end may
            // have moved meanwhile. A later browse must still win.
            if self.follows { self.jumpToEnd() }
        }
    }

    func toTop(isStill: Bool) {
        withAnimation(isStill ? nil : .default) { position.scrollTo(edge: .top) }
    }

    /// Stop following before asking SwiftUI to find this row. Later deltas
    /// cannot turn a deliberate landing into a return to the end.
    func toMessage(_ id: ChatRow.ID, isStill: Bool) {
        follows = false
        withAnimation(isStill ? nil : .default) { position.scrollTo(id: id, anchor: .top) }
    }
}

extension ScrollGeometry {
    /// How far the end of what's shown is past the last line. Nothing where
    /// all of it fits.
    fileprivate var offEnd: CGFloat {
        guard contentSize.height > containerSize.height else { return 0 }
        return visibleRect.maxY - contentInsets.bottom - contentSize.height
    }

    /// Within a screen of the first line.
    fileprivate var isNearTop: Bool {
        contentOffset.y + contentInsets.top < containerSize.height
    }

    /// Whether the last line is in view, or nearly.
    fileprivate var isAtEnd: Bool {
        visibleRect.maxY - contentInsets.bottom >= contentSize.height - Space.tap
    }
}
