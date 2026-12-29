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
    /// The rows that each began the chat, under the day.
    @ObservationIgnored private var starts: Set<ChatRow.ID> = []

    /// Those there have been, with the one there is now.
    func starts(with rows: [ChatRow]) -> Set<ChatRow.ID> {
        if let first = rows.first(where: { !$0.line.isDay }) { starts.insert(first.id) }
        return starts
    }

    /// Until you scroll up, and again once you're back at the newest line.
    private(set) var follows = true
    private var isMoving = false
    /// An animated return is corrected only once it has stopped moving.
    private var isReturning = false
    private var isLanding = false
    private var isManual = false
    private(set) var browses = false
    private(set) var showsPrevious = false
    private(set) var firstVisible: VisibleRow?
    /// Whether every message is in view, as they're laid out and not as
    /// they're guessed: nobody can scroll back in such a chat.
    private(set) var fits = false
    /// Told after a row was measured, by its id, and after anything else that
    /// changes where the rows stand. A jump finishes with it.
    @ObservationIgnored var onMeasure: ((String?) -> Void)?
    @ObservationIgnored private var frames: [String: CGRect] = [:]
    /// None before there are any lines to lay out.
    @ObservationIgnored private var rows: [String]?
    @ObservationIgnored private var began: String?
    @ObservationIgnored private var ranks: [String: Int] = [:]
    @ObservationIgnored private var geometry: ScrollGeometry?
    @ObservationIgnored private var viewport: CGRect?

    func viewport(_ frame: CGRect) {
        viewport = frame
        locate()
        onMeasure?(nil)
    }

    /// The frames of the rows and of the viewport are all on the screen, so
    /// what stands over them and a message that starts above are both
    /// measured, not guessed.
    func measures(_ id: String, frame: CGRect?) {
        // A row may report before the order it's in is known, and then never
        // again. So it's kept, and only those in the order count.
        let before = frames[id]
        guard before != frame else { return }
        frames[id] = frame
        // The rows tell which way a finger moves them. The scroll's offset
        // doesn't, as it changes with the guessed heights too.
        if isManual, let before, let frame, abs(frame.minY - before.minY) > Space.hair {
            let goesBack = frame.minY > before.minY
            if showsPrevious != goesBack { showsPrevious = goesBack }
        }
        locate()
        onMeasure?(id)
    }

    /// Rebuild rank only when reading order changes, not during scrolling.
    func laysOut(_ order: ChatOrder) {
        let under = began != order.began && seesDayOverBeginning ? began : nil
        (rows, began) = (order.rows, order.began)
        ranks = Dictionary(
            order.rows.enumerated().map { ($0.element, $0.offset) }, uniquingKeysWith: min)
        locate()
        // SwiftUI holds the first thing in view. That's the day, which older
        // messages take along to the top: the one it stood over is held.
        if !follows, let group = under.flatMap({ order.groups[$0] }) {
            position = ScrollPosition(id: group, anchor: .top)
        }
    }

    private var seesDayOverBeginning: Bool {
        guard let at = began.flatMap({ ranks[$0] }), let first = firstVisible else { return false }
        return ranks[first.id] == at - 1
    }

    /// The work of one geometry callback depends only on tracked frames,
    /// never on how many older pages have been loaded.
    private func locate() {
        guard let viewport else { return }
        let first = frames.lazy.filter { [ranks] id, frame in
            ranks[id] != nil && frame.maxY > viewport.minY + Space.hair && frame.minY < viewport.maxY
        }.min { ranks[$0.key, default: .max] < ranks[$1.key, default: .max] }
        let visible = first.map {
            VisibleRow(id: $0.key, startsAbove: $0.value.minY < viewport.minY - Space.hair)
        }
        if firstVisible != visible { firstVisible = visible }
        let isWhole = showsAll(in: viewport)
        if fits != isWhole { fits = isWhole }
    }

    private func showsAll(in viewport: CGRect) -> Bool {
        guard let rows, let geometry, geometry.fits else { return false }
        guard let first = rows.first, let last = rows.last else { return true }
        // While a chat opens, the geometry is still that of what stood
        // there before. The rows' own frames aren't.
        guard let first = frames[first], let last = frames[last] else { return false }
        return first.minY >= viewport.minY - Space.hair && last.maxY <= viewport.maxY + Space.hair
    }

    func isAtStart(of id: String) -> Bool {
        guard let frame = frames[id], let viewport else { return false }
        return abs(frame.minY - viewport.minY) <= Space.hair
    }

    /// Whether a jump to a message is over: it stands at the top, or as near
    /// it as the chat's end lets it, and nothing moves any more.
    func hasArrived(at id: String) -> Bool {
        guard !isMoving, let frame = frames[id], let viewport, let geometry else { return false }
        return isAtStart(of: id)
            || frame.minY > viewport.minY && geometry.offEnd >= -Space.hair
    }

    /// Finish a jump using the target's actual frame, after the lazy
    /// estimates and reserved chrome have settled. No timer or row-count
    /// estimate decides arrival.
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
        if isManual, !now.isAtEnd, !browses { browses = true }
        geometry = now
        locate()
        if faded != now.faded { faded = now.faded }
        if isAtEnd != now.isAtEnd { isAtEnd = now.isAtEnd }
        if isNearTop != now.isNearTop { isNearTop = now.isNearTop }
        // Rows not drawn yet have guessed heights. Correct only while the
        // reader follows, never while a finger or an animation moves them.
        if !isMoving, !isReturning { keepsEnd(now.offEnd, startsAtTop: startsAtTop) }
        onMeasure?(nil)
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
            onMeasure?(nil)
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
        // A fresh request each time. Reusing the old position can resolve to
        // the chat's start once older rows came.
        withAnimation(isStill ? nil : .default) { position = ScrollPosition(id: id, anchor: .top) }
    }
}

extension ScrollGeometry {
    /// How far the end of what's shown is past the last line. Nothing where
    /// all of it fits.
    fileprivate var offEnd: CGFloat {
        guard !fits else { return 0 }
        return visibleRect.maxY - contentInsets.bottom - contentSize.height
    }

    fileprivate var fits: Bool { contentSize.height <= containerSize.height }

    /// Within a screen of the first line.
    fileprivate var isNearTop: Bool {
        contentOffset.y + contentInsets.top < containerSize.height
    }

    /// Whether the last line is in view, or nearly.
    fileprivate var isAtEnd: Bool {
        visibleRect.maxY - contentInsets.bottom >= contentSize.height - Space.tap
    }
}
