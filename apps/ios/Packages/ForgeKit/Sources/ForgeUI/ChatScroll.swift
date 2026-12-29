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
    private var isLanding = false
    private var isManual = false
    private(set) var browses = false
    private(set) var showsPrevious = false
    private(set) var firstVisible: String?
    private(set) var startsAbove = false
    @ObservationIgnored private var frames: [String: CGRect] = [:]
    @ObservationIgnored private var ranks: [String: Int] = [:]
    @ObservationIgnored private var geometry: ScrollGeometry?
    @ObservationIgnored private var viewport: CGRect?

    func viewport(_ frame: CGRect) {
        viewport = frame
        locateFirst()
    }

    /// Rows report their frames in the scroll view's own coordinates, so
    /// top chrome and a partial first message are both measured, not guessed.
    func measures(_ id: String, frame: CGRect?) {
        // A disappearing or replaced row may report late. Only the current
        // order can contribute a frame, and disappearance drops it at once.
        let kept = ranks[id] == nil ? nil : frame
        guard frames[id] != kept else { return }
        frames[id] = kept
        locateFirst()
    }

    /// Rebuild rank only when reading order changes, not during scrolling.
    func laysOut(_ rows: [String]) {
        ranks = Dictionary(rows.enumerated().map { ($0.element, $0.offset) }, uniquingKeysWith: min)
        frames = frames.filter { ranks[$0.key] != nil }
        locateFirst()
    }

    private func locateFirst() {
        guard let geometry else { return }
        // Rows and the proposed viewport are measured in the same global
        // space. containerSize already excludes both insets; it is not the
        // full screen's height.
        let top = viewport?.minY ?? geometry.contentInsets.top
        let bottom = top + (viewport?.height ?? geometry.containerSize.height)
        // The work of one geometry callback depends only on tracked
        // frames, never on how many older pages have been loaded.
        let first = frames.lazy.filter { _, frame in
            frame.maxY > top && frame.minY < bottom
        }.min { ranks[$0.key, default: .max] < ranks[$1.key, default: .max] }?.key
        if firstVisible != first { firstVisible = first }
        let above = first.flatMap { frames[$0]?.minY }.map { $0 < top - Space.hair } ?? false
        if startsAbove != above { startsAbove = above }
    }

    func isAtStart(of id: String) -> Bool {
        guard let frame = frames[id], let viewport else { return false }
        return abs(frame.minY - viewport.minY) <= Space.hair
    }

    /// Finish a jump using the target's actual frame, after the lazy
    /// estimates and reserved chrome have settled. No timer or row-count
    /// estimate decides arrival. The screen cancels this on any manual move.
    func alignMessage(_ id: String) {
        guard !isMoving, frames[id] != nil else { return }
        var atOnce = Transaction()
        atOnce.disablesAnimations = true
        withTransaction(atOnce) { position.scrollTo(id: id, anchor: .top) }
    }

    /// A deliberate search must stop following before its first page, not
    /// only when a target is eventually found.
    func browse() {
        follows = false
        browses = true
        showsPrevious = true
        isLanding = true
    }

    /// Told at each step of a scroll, so it writes only what's new.
    func stands(_ now: ScrollGeometry, startsAtTop: Bool) {
        if isManual, let geometry,
            geometry.contentSize == now.contentSize,
            geometry.containerSize == now.containerSize,
            geometry.contentInsets == now.contentInsets {
            let before = geometry.contentOffset.y
            if now.contentOffset.y < before - Space.hair { showsPrevious = true }
            if now.contentOffset.y > before + Space.hair { showsPrevious = false }
        }
        if isManual, !now.isAtEnd { browses = true }
        geometry = now
        locateFirst()
        if faded != now.faded { faded = now.faded }
        if isAtEnd != now.isAtEnd { isAtEnd = now.isAtEnd }
        if isNearTop != now.isNearTop { isNearTop = now.isNearTop }
        // Rows not drawn yet have guessed heights. Correct only while the
        // reader follows, never while a finger or an animation moves them.
        if !isMoving, !isReturning { keepsEnd(now.offEnd, startsAtTop: startsAtTop) }
    }

    func moves(_ phase: ScrollPhase, in geometry: ScrollGeometry, startsAtTop: Bool) {
        isMoving = phase != .idle
        isManual = phase == .tracking || phase == .interacting || phase == .decelerating
        switch phase {
        case .interacting:
            if !browses { showsPrevious = true }
            follows = false
            isLanding = false
            // A retained programmatic edge/identity must no longer pin
            // the viewport once the person takes over.
            position = ScrollPosition()
        case .idle:
            follows = follows || (!isLanding && geometry.isAtEnd)
            if follows, geometry.isAtEnd { browses = false; showsPrevious = false }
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
        isLanding = false
        browses = false
        showsPrevious = false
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
        browse()
        withAnimation(isStill ? nil : .default) { position.scrollTo(edge: .top) }
    }

    /// Stop following before asking SwiftUI to find this row. Later deltas
    /// cannot turn a deliberate landing into a return to the end.
    func toMessage<ID: Hashable & Sendable>(_ id: ID, isStill: Bool) {
        browse()
        // Start a fresh request even if a prepend expanded the group last
        // visited. Reusing the old position can resolve to the chat's start
        // instead of the newly inserted row in that same group.
        withAnimation(isStill ? nil : .default) { position = ScrollPosition(id: id, anchor: .top) }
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
