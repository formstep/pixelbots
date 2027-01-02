import Observation
import SwiftUI

/// Where one open chat stands. Following belongs to the reader, not to the
/// arrival of another piece of a reply.
@MainActor @Observable
final class ChatScroll {
    /// Nowhere in particular. SwiftUI keeps the group in view in it, and with
    /// that its place when older messages come over it. It does so only while
    /// it knows what the groups are called.
    private static let free = ScrollPosition(idType: ChatAnchor.self)
    var position = free
    private(set) var isAtEnd = true
    // Requesting the bottom does not mean SwiftUI has reached it.
    // Keep the control tappable through any remaining momentum.
    private var returning = false
    var showsNewest: Bool { returning || (!isAtEnd && !follows) }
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
    let motion = ChatMotion()
    private var isManual = false
    /// A tap can interrupt a coasting scroll before its last geometry
    /// callbacks. Only a fresh interaction can reclaim a deliberate jump.
    private var isBrowsingByHand: Bool { isManual && !follows && isReaders }
    /// Track one row per gesture. A tiny correction or a reply growing
    /// below it must not hide the button just as it becomes tappable.
    @ObservationIgnored private var direction: (id: String, y: CGFloat)?

    /// What the app does with the chat's place. Until it's over, or somebody
    /// scrolls, the chat's position may be held.
    private enum Move: Equatable {
        /// The reader moves the chat, or it follows.
        case none
        /// To a message, last asked for while the chat stood there.
        case jump(from: CGFloat?)
        /// Stays where you asked to be, also at the end.
        case stay(owes: Step?)
        /// Looks for where you asked to be. What you read stays in its place.
        case search(owes: Step?)
        case toTop
        /// Holds what's read while older messages come over it.
        case hold(owes: Step?)

        var owes: Step? {
            get {
                switch self {
                case .stay(let step), .search(let step), .hold(let step): step
                case .none, .jump, .toTop: nil
                }
            }
            set {
                switch self {
                case .stay: self = .stay(owes: newValue)
                case .search: self = .search(owes: newValue)
                case .hold: self = .hold(owes: newValue)
                case .none, .jump, .toTop: break
                }
            }
        }
    }
    /// A step of the app's that is still to be told, and is nobody's scroll.
    private enum Step {
        /// The last of a jump: a row is measured before the scroll tells
        /// that it moved. Or what's read goes on in its place under a lane
        /// of another height.
        case any
        /// Older messages came over what's read: the new height is told
        /// first, and then the move that holds the place.
        case down

        func isPaid(by moved: CGFloat) -> Bool {
            self == .down ? moved > 1 : abs(moved) > 1
        }
    }
    @ObservationIgnored private var move = Move.none
    /// Told when the reader takes the chat over from the app.
    @ObservationIgnored var onTakeover: (() -> Void)?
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
    @ObservationIgnored private var groups: [ChatAnchor: CGRect] = [:]
    /// Those as they stood before older messages came. A group may tell its
    /// new frame before their order is known.
    @ObservationIgnored private var read: [ChatAnchor: CGRect] = [:]
    @ObservationIgnored private var groupOf: [String: ChatAnchor] = [:]
    @ObservationIgnored private var seeksNewest = false
    /// The budget belongs to a layout turn, even if an intermediate
    /// measurement briefly says the end was reached.
    @ObservationIgnored private var misses = 0
    @ObservationIgnored private var retryEnd = false
    @ObservationIgnored private var nextTry: Task<Void, Never>?
    private static let missesAtOnce = 4
    /// How many groups a jump went on by itself.
    @ObservationIgnored private var steps = 0
    @ObservationIgnored private var nextStep: Task<Void, Never>?
    private static let mostSteps = 30
    /// None before there are any lines to lay out.
    @ObservationIgnored private var rows: [String]?
    @ObservationIgnored private var began: String?
    @ObservationIgnored private var later: Set<String> = []
    @ObservationIgnored private var ranks: [String: Int] = [:]
    @ObservationIgnored private var geometry: ScrollGeometry?
    @ObservationIgnored private var viewport: CGRect?
    /// Where the reader was before the viewport got another size. SwiftUI puts
    /// that right in a step of its own.
    @ObservationIgnored private var placed: Placed?

    /// What stood at the top of the viewport, and how far the chat was
    /// scrolled. SwiftUI keeps the one or the other: where the viewport itself
    /// moves, as in the Mac app, the first. Under a phone's bar that grows it
    /// has been seen to go to the first and then back to the second, each in
    /// a step of its own, and neither is the reader's.
    private struct Placed {
        let place: CGFloat
        let offset: CGFloat

        init(_ geometry: ScrollGeometry) {
            (place, offset) = (geometry.place, geometry.contentOffset.y)
        }

        func isWhere(_ geometry: ScrollGeometry) -> Bool {
            abs(geometry.place - place) <= 1 || abs(geometry.contentOffset.y - offset) <= 1
        }
    }

    func viewport(_ frame: CGRect) {
        let before = viewport
        viewport = frame
        // It's told before the rows go along with it.
        if case .search = move, let before, before.minY != frame.minY,
            let group = firstVisible.flatMap({ groupOf[$0.id] }), let stands = groups[group]
        {
            move.owes = .any
            holds(group, at: stands)
        }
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
        if isBrowsingByHand, let before, let frame, firstVisible == nil || firstVisible?.id == id {
            let origin = direction.flatMap { $0.id == id ? $0.y : nil } ?? before.minY
            let delta = frame.minY - origin
            if abs(delta) >= Space.s {
                if showsPrevious != (delta > 0) { showsPrevious = delta > 0 }
                direction = (id, frame.minY)
            } else {
                direction = (id, origin)
            }
        }
        // Only a row at or ahead of a leading edge can change that
        // edge. The two ends also decide whether the entire chat fits.
        let rank = ranks[id] ?? .max
        if rank <= firstRank || id == rows?.first || id == rows?.last { locate() }
        onMeasure?(id)
    }

    func measures(_ group: ChatAnchor, frame: CGRect?) {
        groups[group] = frame
        // The scroll can report the bottom before the lazy page appears.
        if group == .newest, frame != nil, returning, isAtEnd, !missesNewest { returning = false }
    }

    /// Rebuild rank only when reading order changes, not during scrolling.
    func laysOut(_ order: ChatOrder) {
        let under = began != order.began && seesDayOverBeginning ? began : nil
        if began != order.began, !follows, seesMessages { owesStepDown() }
        (rows, began, later, groupOf) = (order.rows, order.began, order.later, order.groups)
        if let began { starts.insert(began) }
        ranks = Dictionary(
            order.rows.enumerated().map { ($0.element, $0.offset) }, uniquingKeysWith: min)
        locate()
        // SwiftUI holds the first thing in view. That's the day, which older
        // messages take along to the top: the one it stood over is held.
        if !follows, let group = under.flatMap({ order.groups[$0] }) {
            holds(group, at: read[group])
        }
        read = [:]
    }

    /// Keeps a group where it stands. SwiftUI takes that as the point that's
    /// as far down the group as it's down the viewport. One as high as the
    /// viewport has no such point, and goes to the top.
    private func holds(_ group: ChatAnchor, at frame: CGRect?) {
        var anchor = UnitPoint.top
        if let viewport, let frame, abs(viewport.height - frame.height) >= 1 {
            anchor.y = (frame.minY - viewport.minY) / (viewport.height - frame.height)
        }
        position = ScrollPosition(id: group, anchor: anchor)
    }

    private func owesStepDown() {
        // The steps under a finger aren't read, so then none is owed.
        let step: Step? = isManual ? nil : .down
        switch move {
        case .none: move = .hold(owes: step)
        case .hold, .stay, .search: move.owes = step
        case .jump, .toTop: break
        }
    }

    /// Whether the top of what's in view is a message or the day over the
    /// first, and not what a card asks for: older ones come over it then.
    private var seesMessages: Bool {
        guard let at = began.flatMap({ ranks[$0] }), let first = firstVisible.flatMap({ ranks[$0.id] })
        else { return false }
        return first >= at - 1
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
    @ObservationIgnored private var firstRank = Int.max

    private func locate() {
        guard let viewport else { return }
        var top = Int.max
        var lane = Int.max
        var visible: VisibleRow?
        var under: (key: String, value: CGRect)?
        let edge = viewport.minY + Space.hair
        let fadeEdge = viewport.minY + Space.l
        for (id, frame) in frames where frame.maxY > edge && frame.minY < viewport.maxY {
            guard let rank = ranks[id] else { continue }
            if rank < top {
                top = rank
                visible = VisibleRow(id: id, startsAbove: frame.minY < viewport.minY - Space.hair)
            }
            if rank < lane && frame.maxY > fadeEdge {
                lane = rank
                under = (id, frame)
            }
        }
        firstRank = max(top, lane)
        if firstVisible != visible { firstVisible = visible }
        let isWhole = showsAll(in: viewport)
        if fits != isWhole { fits = isWhole }
        let fade = fadeUnderLane(in: viewport, first: under)
        if fadedUnderLane != fade { fadedUnderLane = fade }
    }

    /// How much of the message at the top has gone, of the `space-l` after
    /// which the fade is whole. The room under a message is more than that. So
    /// once only room is left in the fade, the next one counts, and nothing
    /// is seen to change.
    private func fadeUnderLane(in viewport: CGRect, first: (key: String, value: CGRect)?) -> CGFloat {
        guard let first,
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
        guard !motion.isOn, let frame = frames[id], let viewport, let geometry else { return false }
        return isAtStart(of: id)
            || (viewport.minY..<viewport.maxY).contains(frame.minY) && geometry.offEnd >= -Space.hair
    }

    /// The jump is over, and whoever moves the chat now is the reader.
    func lands() {
        endsJump()
        position = Self.free
    }

    /// Without letting go of the place, which something else may hold by now.
    func endsJump() {
        nextStep?.cancel()
        nextStep = nil
        onMeasure = nil
        guard case .jump(let from) = move else { return }
        move = .stay(owes: from != nil && from == geometry?.contentOffset.y ? .any : nil)
    }

    /// Finish a jump using the target's actual frame, after the lazy
    /// estimates and reserved chrome have settled. No timer or row-count
    /// estimate decides arrival.
    func alignMessage(_ id: String) {
        guard !motion.isOn else { return }
        guard way(to: id) == nil else { return walks(to: id) }
        guard frames[id] != nil else { return }
        move = .jump(from: geometry?.contentOffset.y)
        atOnce { position.scrollTo(id: id, anchor: .top) }
    }

    /// Beside one very high message SwiftUI's guess of where another stands is
    /// far off, and it stays where it came to. Then the chat goes on from one
    /// group to the next: that one stands where it's guessed. A turn later, as
    /// the groups are measured only after the scroll tells that it moved.
    private func walks(to id: String) {
        guard nextStep == nil, steps < Self.mostSteps else { return }
        nextStep = Task { [weak self] in
            guard let self, !Task.isCancelled else { return }
            nextStep = nil
            guard case .jump = move, !motion.isOn else { return }
            guard let next = way(to: id) else { return alignMessage(id) }
            steps += 1
            atOnce { position = ScrollPosition(id: next, anchor: .top) }
        }
    }

    /// The group beside those in view on the way to a message. None once its
    /// own is among them.
    private func way(to id: String) -> ChatAnchor? {
        guard let rows, let there = ranks[id], let first = rows.firstIndex(where: isInView),
            let last = rows.lastIndex(where: isInView), !(first...last).contains(there)
        else { return nil }
        return groupOf[rows[there < first ? first - 1 : last + 1]]
    }

    private func isInView(_ row: String) -> Bool {
        guard let viewport, let group = groupOf[row].flatMap({ groups[$0] }) else { return false }
        return group.maxY > viewport.minY && group.minY < viewport.maxY
    }

    private func atOnce(_ move: () -> Void) {
        var transaction = Transaction()
        transaction.disablesAnimations = true
        withTransaction(transaction, move)
    }

    /// A deliberate search must stop following before its first page, not
    /// only when a target is eventually found.
    func browse() {
        cancelEndRetry()
        follows = false
        browses = true
        showsPrevious = true
        move = .search(owes: nil)
    }

    /// Told at each step of a scroll, so it writes only what's new.
    func stands(_ now: ScrollGeometry, startsAtTop: Bool) {
        if isBrowsingByHand, !now.isAtEnd, !browses { browses = true }
        if let geometry, !isManual { reads(from: geometry, to: now, startsAtTop: startsAtTop) }
        geometry = now
        locate()
        if faded != now.faded { faded = now.faded }
        if isAtEnd != now.isAtEnd { isAtEnd = now.isAtEnd }
        if returning && now.isAtEnd && !missesNewest { returning = false }
        if isNearTop != now.isNearTop { isNearTop = now.isNearTop }
        // Rows not drawn yet have guessed heights. Correct only while the
        // reader follows, never while a finger or an animation moves them.
        if !motion.isOn { keepsEnd(now.offEnd, startsAtTop: startsAtTop) }
        onMeasure?(nil)
    }

    /// VoiceOver, a keyboard and the system scroll without a finger, and it
    /// isn't sure they tell a phase. What the app moves itself is left out,
    /// and so is what moves by itself: a line that grows leaves the offset,
    /// and a corrected guess of what's above leaves how far the end is.
    private func reads(from before: ScrollGeometry, to now: ScrollGeometry, startsAtTop: Bool) {
        let moved = now.contentOffset.y - before.contentOffset.y
        guard !takesAsOurs(moved) else { return }
        guard before.containerSize == now.containerSize, before.contentInsets == now.contentInsets
        else {
            placed = placed ?? Placed(before)
            return
        }
        defer { if moved != 0 { placed = nil } }
        if let placed, moved != 0, placed.isWhere(now) { return }
        if moved < -1, now.offEnd - before.offEnd < -1, !now.isAtEnd {
            // A lazy stack can revise a row’s height and move its origin in
            // opposite directions as the last preview loads. A manual gesture
            // has already taken over before this phase-less path.
            if follows, !startsAtTop, now.contentSize.height > before.contentSize.height { return }
            // Until it once stood at the end it's still being opened.
            guard !follows || startsAtTop || abs(before.offEnd) <= 1 else { return }
            takesOver()
            if !browses { browses = true }
            if !showsPrevious { showsPrevious = true }
        } else if moved > 0, !follows, before.contentSize == now.contentSize {
            if moved > 1 {
                takesOver()
                if showsPrevious { showsPrevious = false }
            }
            // The last steps of an animated scroll are shorter than a point.
            if move == .none, abs(now.offEnd) <= 1 { resumes() }
        }
    }

    /// Whether the app itself moved the chat by so much. If that's the step
    /// it owed, it owes none any more.
    private func takesAsOurs(_ moved: CGFloat) -> Bool {
        switch move {
        case .jump: return true
        case .toTop: return moved < 0
        case .none, .stay, .search, .hold:
            guard let step = move.owes, step.isPaid(by: moved) else { return false }
            move.owes = nil
            return true
        }
    }

    /// The reader moves the chat now, with a finger or without. Whatever the
    /// app held or looked for is over: a position kept would pin the chat.
    private func takesOver() {
        guard follows || move != .none else { return }
        endsJump()
        cancelEndRetry()
        (move, follows) = (.none, false)
        position = Self.free
        onTakeover?()
    }

    /// The reader came back to the newest line.
    private func resumes() {
        (move, follows) = (.none, true)
        browses = false
        showsPrevious = false
    }

    /// Whether a scroll that ends at the newest line is the reader's return:
    /// a place you asked for isn't left by itself.
    private var isReaders: Bool {
        switch move {
        case .none, .hold: true
        case .jump, .stay, .search, .toTop: false
        }
    }

    func moves(_ phase: ScrollPhase, in geometry: ScrollGeometry, startsAtTop: Bool) {
        let wasManual = isManual
        if phase == .idle { motion.ends() } else { motion.begins() }
        isManual = phase == .tracking || phase == .interacting || phase == .decelerating
        switch phase {
        case .interacting:
            direction = nil
            placed = nil
            if !browses { showsPrevious = true }
            takesOver()
        case .idle:
            direction = nil
            // A short drag away from newest is deliberate. Only a
            // non-touch scroll may settle a little short and snap down.
            if isReaders, geometry.isAtEnd || (!wasManual && geometry.isNearEnd) { resumes() }
            // Coasting can consume the first edge request. Address the
            // newest group directly once the gesture is over.
            keepsEnd(geometry.offEnd, startsAtTop: startsAtTop, byName: returning && !geometry.isAtEnd)
            onMeasure?(nil)
        default: break
        }
    }

    /// Back once older messages can come in. SwiftUI doesn't hold the chat's
    /// place while a finger drags it or while it runs on, so they wait for its
    /// end. A finger that only rests isn't told of: they may still come under
    /// it, just before it drags, and what's read then goes along with it.
    func awaitsOlder() async {
        await motion.isOver()
        read = groups
    }

    /// At once, whatever else moves: an animated scroll while the chat
    /// opens has been seen to stop at the top and never report completion.
    private func keepsEnd(_ off: CGFloat, startsAtTop: Bool, byName: Bool = false) {
        guard follows, !startsAtTop || returning else { return }
        let sought = seeksNewest
        seeksNewest = byName || (missesNewest && (sought || abs(off) <= 1))
        retryEnd = seeksNewest || sought || abs(off) > 1
        guard retryEnd else { return }
        // A tab switch can alternate the viewport between two heights.
        // Count both edge and named jumps, then let layout finish before
        // correcting again. A final, settled measurement cancels the retry.
        if nextTry == nil {
            nextTry = Task { [weak self] in
                guard let self, !Task.isCancelled else { return }
                let pending = retryEnd && misses > Self.missesAtOnce
                (nextTry, misses) = (nil, 0)
                if pending, follows, !motion.isOn { jumpToEnd() }
            }
        }
        misses += 1
        if misses <= Self.missesAtOnce { jumpToEnd() }
    }

    /// One very high row leads SwiftUI's guess of the end so far astray that
    /// it says it's there with the newest group not laid out, and shows
    /// nothing. Then it's asked for by name, until it is.
    private var missesNewest: Bool {
        // During a jump the previous page may have gone already, and
        // the destination may be prefetched entirely off screen.
        if returning, let last = rows?.last, groupOf[last] == .newest {
            return viewport == nil ? groups[.newest] == nil : !isInView(last)
        }
        return rows?.isEmpty == false && !groups.isEmpty && groups[.newest] == nil
    }

    private func jumpToEnd() {
        atOnce {
            if seeksNewest {
                position = ScrollPosition(id: ChatAnchor.newest, anchor: .bottom)
            } else {
                position.scrollTo(edge: .bottom)
            }
        }
    }

    private func cancelEndRetry() {
        returning = false
        nextTry?.cancel()
        nextTry = nil
        misses = 0
        retryEnd = false
        seeksNewest = false
    }

    /// One transaction for the return and the change in available height.
    /// An animation through estimated lazy pages can stop short or overshoot.
    /// Only actual layout changes need the normal following corrections.
    func toEnd() {
        let keepArrow = showsNewest
        endsJump()
        cancelEndRetry()
        returning = keepArrow
        atOnce {
            resumes()
            position = Self.free
            position.scrollTo(edge: .bottom)
        }
    }

    func toTop(isStill: Bool) {
        endsJump()
        browse()
        move = .toTop
        if isStill { return position.scrollTo(edge: .top) }
        withAnimation(.default, completionCriteria: .removed) {
            position.scrollTo(edge: .top)
        } completion: {
            // Then it's there, unless somebody went elsewhere.
            guard self.position.edge == .top else { return }
            self.atOnce { self.position.scrollTo(edge: .top) }
        }
    }

    /// A measured message in a visible group is already addressable. Going to its page
    /// first would briefly show a different message and can be a no-op
    /// when the page already stands at the top.
    func seek(_ id: String, in group: ChatAnchor?) {
        if let group, frames[id] == nil || !isInView(id) {
            toMessage(group)
        } else {
            toMessage(id)
        }
    }

    /// Stop following before asking SwiftUI to find this row. Later deltas
    /// cannot turn a deliberate landing into a return to the end. It goes at
    /// once for everyone: nothing shows yet that an animated jump lands.
    func toMessage<ID: Hashable & Sendable>(_ id: ID) {
        nextStep?.cancel()
        nextStep = nil
        browse()
        steps = 0
        move = .jump(from: geometry?.contentOffset.y)
        // A fresh request each time. Reusing the old position can resolve to
        // the chat's start once older rows came.
        atOnce { position = ScrollPosition(id: id, anchor: .top) }
    }
}

extension ScrollGeometry {
    /// How far the end of what's shown is past the last line. Nothing where
    /// all of it fits.
    fileprivate var offEnd: CGFloat {
        guard !fits else { return 0 }
        return visibleRect.maxY - contentInsets.bottom - contentSize.height
    }

    /// What's at the top of the viewport, in the chat.
    fileprivate var place: CGFloat { contentOffset.y + contentInsets.top }

    fileprivate var fits: Bool { contentSize.height <= containerSize.height }

    /// Within a screen of the first line.
    fileprivate var isNearTop: Bool {
        contentOffset.y + contentInsets.top < containerSize.height
    }

    fileprivate var isAtEnd: Bool {
        visibleRect.maxY - contentInsets.bottom >= contentSize.height - 1
    }

    fileprivate var isNearEnd: Bool {
        visibleRect.maxY - contentInsets.bottom >= contentSize.height - Space.tap
    }
}
