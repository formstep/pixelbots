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
    /// The same under the previous message's lane, where it goes by the
    /// message at the top: one you jumped to starts there in its full color.
    private(set) var fadedUnderLane: CGFloat = 0
    /// The rows that each began the chat, under the day.
    @ObservationIgnored private(set) var starts: Set<ChatRow.ID> = []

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
    /// Where the chat stood when a jump last asked it to move.
    @ObservationIgnored private var askedAt: CGFloat?
    /// A row is measured before the scroll tells that it moved. So a jump can
    /// be over with its last step still to be told, which is nobody's scroll.
    @ObservationIgnored private var owesMove = false
    @ObservationIgnored private var frames: [String: CGRect] = [:]
    /// None before there are any lines to lay out.
    @ObservationIgnored private var rows: [String]?
    @ObservationIgnored private var began: String?
    @ObservationIgnored private var later: Set<String> = []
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
        if ["m75", "m65", "m35"].contains(id) { print("TRACE row", id, frame?.minY as Any) }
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
        (rows, began, later) = (order.rows, order.began, order.later)
        if let began { starts.insert(began) }
        ranks = Dictionary(
            order.rows.enumerated().map { ($0.element, $0.offset) }, uniquingKeysWith: min)
        locate()
        // SwiftUI holds the first thing in view. That's the day, which older
        // messages take along to the top: the one it stood over is held.
        if !follows, let group = under.flatMap({ order.groups[$0] }) {
            position = ScrollPosition(id: group, anchor: .top)
        }
    }

    /// Lower than where the chat's first line rests, something stands over the
    /// day, as a card's head does at a large text size: SwiftUI holds that.
    private var seesDayOverBeginning: Bool {
        guard let at = began.flatMap({ ranks[$0] }), let first = firstVisible,
            let viewport, let day = frames[first.id]
        else { return false }
        return ranks[first.id] == at - 1 && day.minY <= viewport.minY + Space.s + Space.hair
    }

    /// The work of one geometry callback depends only on tracked frames,
    /// never on how many older pages have been loaded.
    private func locate() {
        guard let viewport else { return }
        let visible = first(in: viewport, from: viewport.minY + Space.hair).map {
            VisibleRow(id: $0.key, startsAbove: $0.value.minY < viewport.minY - Space.hair)
        }
        if firstVisible != visible { firstVisible = visible }
        let isWhole = showsAll(in: viewport)
        if fits != isWhole { fits = isWhole }
        let fade = fadeUnderLane(in: viewport)
        if fadedUnderLane != fade { fadedUnderLane = fade }
    }

    /// The first row in reading order that ends below `top`.
    private func first(in viewport: CGRect, from top: CGFloat) -> (key: String, value: CGRect)? {
        frames.lazy.filter { [ranks] id, frame in
            ranks[id] != nil && frame.maxY > top && frame.minY < viewport.maxY
        }.min { ranks[$0.key, default: .max] < ranks[$1.key, default: .max] }
    }

    /// How much of the message at the top has gone, of the `space-l` after
    /// which the fade is whole. The room under a message is more than that. So
    /// once only room is left in the fade, the next one counts, and nothing
    /// is seen to change.
    private func fadeUnderLane(in viewport: CGRect) -> CGFloat {
        guard let first = first(in: viewport, from: viewport.minY + Space.l),
            first.value.minY <= viewport.minY + Space.xxl
        // What isn't tracked stands there: a card's head, or what isn't sent.
        else { return geometry?.faded ?? 0 }
        guard !later.contains(first.key) else { return 1 }
        let gone = viewport.minY - first.value.minY
        return gone > Space.hair ? min(gone / Space.l, 1) : 0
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

    /// The jump is over, and whoever moves the chat now is the reader.
    func lands() {
        onMeasure = nil
        print("TRACE lands")
        position = ScrollPosition()
        owesMove = askedAt != nil && askedAt == geometry?.contentOffset.y
    }

    /// Finish a jump using the target's actual frame, after the lazy
    /// estimates and reserved chrome have settled. No timer or row-count
    /// estimate decides arrival.
    func alignMessage(_ id: String) {
        guard !isMoving, frames[id] != nil else { return }
        jump(to: id)
    }

    private func jump<ID: Hashable & Sendable>(to id: ID) {
        askedAt = geometry?.contentOffset.y
        print("TRACE jump", id)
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
        if browses { print("TRACE stands", now.contentOffset.y, now.contentSize.height, isMoving, owesMove) }
        if isManual, !now.isAtEnd, !browses { browses = true }
        if let geometry, !isManual { reads(from: geometry, to: now, startsAtTop: startsAtTop) }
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

    /// VoiceOver, a keyboard and the system scroll without a finger, and it
    /// isn't sure they tell a phase. What the app moves itself is left out,
    /// and so is what moves by itself: a line that grows leaves the offset,
    /// and a corrected guess of what's above leaves how far the end is.
    private func reads(from before: ScrollGeometry, to now: ScrollGeometry, startsAtTop: Bool) {
        guard onMeasure == nil, !isReturning else { return }
        let moved = now.contentOffset.y - before.contentOffset.y
        if owesMove, abs(moved) > 1 {
            owesMove = false
            return
        }
        guard before.containerSize == now.containerSize, before.contentInsets == now.contentInsets
        else { return }
        if moved < -1, now.offEnd - before.offEnd < -1, !now.isAtEnd {
            if follows {
                // Until it once stood at the end it's still being opened.
                guard startsAtTop || abs(before.offEnd) <= 1 else { return }
                follows = false
                position = ScrollPosition()
            }
            isLanding = false
            if !browses { browses = true }
            if !showsPrevious { showsPrevious = true }
        } else if moved > 1, before.contentSize == now.contentSize {
            if showsPrevious { showsPrevious = false }
            guard !follows, abs(now.offEnd) <= 1 else { return }
            follows = true
            isLanding = false
            browses = false
        }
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
        if isStill { return position.scrollTo(edge: .top) }
        withAnimation(.default, completionCriteria: .removed) {
            position.scrollTo(edge: .top)
        } completion: {
            // As with a jump: it's there, unless somebody went elsewhere.
            guard self.position.edge == .top else { return }
            var atOnce = Transaction()
            atOnce.disablesAnimations = true
            withTransaction(atOnce) { self.position.scrollTo(edge: .top) }
        }
    }

    /// Stop following before asking SwiftUI to find this row. Later deltas
    /// cannot turn a deliberate landing into a return to the end.
    func toMessage<ID: Hashable & Sendable>(_ id: ID, isStill: Bool) {
        browse()
        print("TRACE toMessage", id)
        (askedAt, owesMove) = (geometry?.contentOffset.y, false)
        // A fresh request each time. Reusing the old position can resolve to
        // the chat's start once older rows came.
        let fresh = ScrollPosition(id: id, anchor: .top)
        if isStill { return position = fresh }
        withAnimation(.default, completionCriteria: .removed) {
            position = fresh
        } completion: {
            print("TRACE completed", id)
            // An animated scroll can end where it began. The jump still goes
            // on then, and nobody has asked for another place.
            guard self.onMeasure != nil, self.position.viewID(type: ID.self) == id else { return }
            self.jump(to: id)
        }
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
