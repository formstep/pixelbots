import SwiftUI
import Testing

@testable import ForgeUI

@MainActor
struct ChatScrollTests {
    @Test func aMessageJumpStopsFollowingBeforeGeometryChanges() {
        let scroll = ChatScroll()
        scroll.toMessage("your-message")
        #expect(!scroll.follows)
        #expect(scroll.position.viewID(type: String.self) == "your-message")
        // The bottom moves away when a reply grows. It cannot replace the
        // target with an unsolicited return to newest.
        scroll.stands(geometry(at: 200), startsAtTop: false)
        #expect(!scroll.isAtEnd)
        #expect(scroll.position.viewID(type: String.self) == "your-message")
        scroll.toEnd()
        #expect(scroll.follows)
        #expect(scroll.position.edge == .bottom)
    }

    @Test func aGroupCanBeVisitedAgainAfterARowJump() {
        let scroll = ChatScroll()
        let group = ChatAnchor.history("group-end")
        scroll.toMessage(group)
        #expect(scroll.position.viewID(type: ChatAnchor.self) == group)
        scroll.toMessage("message")
        #expect(scroll.position.viewID(type: String.self) == "message")
        // The screen interleaves group and row destinations, and can visit
        // the same group again after a prepend. Each keeps its own identity.
        scroll.toMessage(group)
        #expect(scroll.position.viewID(type: ChatAnchor.self) == group)
        #expect(scroll.position.viewID(type: String.self) == nil)
        #expect(!scroll.follows)
    }

    @Test func aMeasuredMessageInTheVisiblePageNeedsOnlyOneMove() {
        let scroll = ChatScroll()
        let page = ChatAnchor.history("last")
        scroll.laysOut(ChatOrder(rows: ["first", "last"], groups: ["first": page, "last": page]))
        scroll.viewport(CGRect(x: 0, y: 0, width: 400, height: 600))
        scroll.measures(page, frame: CGRect(x: 0, y: -180, width: 400, height: 300))
        scroll.measures("first", frame: CGRect(x: 0, y: -180, width: 400, height: 40))
        scroll.seek("first", in: page)
        #expect(scroll.position.viewID(type: String.self) == "first")
        // A prefetched page may already have frames but no addressable rows.
        scroll.measures(page, frame: CGRect(x: 0, y: -480, width: 400, height: 300))
        scroll.seek("first", in: page)
        #expect(scroll.position.viewID(type: ChatAnchor.self) == page)
    }

    @Test(arguments: [false, true])
    func newestCancelsAPendingJumpEvenWhileCoasting(_ idleBeforeLanding: Bool) {
        let scroll = ChatScroll()
        scroll.moves(.decelerating, in: geometry(at: 200), startsAtTop: false)
        scroll.toMessage("first")
        var measurements = 0
        scroll.onMeasure = { _ in measurements += 1 }
        scroll.toEnd()
        if idleBeforeLanding {
            // The old gesture reports one more movement, then stops
            // before the new bottom position has been measured.
            scroll.measures("first", frame: CGRect(x: 0, y: 10, width: 400, height: 60))
            scroll.stands(geometry(at: 240), startsAtTop: false)
            scroll.measures("first", frame: CGRect(x: 0, y: 40, width: 400, height: 60))
            #expect(!scroll.browses && !scroll.showsPrevious)
            scroll.moves(.idle, in: geometry(at: 240), startsAtTop: false)
        }
        scroll.stands(geometry(at: 600), startsAtTop: false)
        if !idleBeforeLanding { scroll.moves(.idle, in: geometry(at: 600), startsAtTop: false) }
        #expect(measurements == 0)
        #expect(scroll.follows && !scroll.browses && !scroll.showsPrevious)
        #expect(scroll.position.edge == .bottom)
        scroll.moves(.interacting, in: geometry(at: 600), startsAtTop: false)
        scroll.stands(geometry(at: 450), startsAtTop: false)
        #expect(!scroll.follows && scroll.browses && scroll.showsPrevious)
    }

    @Test func aShortSwipeAwayKeepsTheArrowUntilTheRequestedReturnArrives() {
        let scroll = ChatScroll()
        let bottom = geometry(at: 600)
        let above = geometry(at: 570)
        scroll.stands(bottom, startsAtTop: false)
        scroll.moves(.interacting, in: bottom, startsAtTop: false)
        scroll.stands(above, startsAtTop: false)
        scroll.moves(.decelerating, in: above, startsAtTop: false)
        #expect(!scroll.isAtEnd && scroll.browses)
        scroll.moves(.idle, in: above, startsAtTop: false)
        #expect(!scroll.follows && scroll.showsNewest)
        scroll.toEnd()
        #expect(scroll.showsNewest && scroll.position.edge == .bottom)
        scroll.stands(bottom, startsAtTop: false)
        #expect(!scroll.showsNewest && scroll.follows)
    }

    @Test func aReturnConsumedByMomentumRetriesOnceTheChatStops() {
        let scroll = ChatScroll()
        let above = geometry(at: 200)
        scroll.moves(.interacting, in: above, startsAtTop: false)
        scroll.stands(above, startsAtTop: false)
        scroll.moves(.decelerating, in: above, startsAtTop: false)
        scroll.toEnd()
        #expect(scroll.showsNewest)
        scroll.stands(geometry(at: 180), startsAtTop: false)
        scroll.moves(.idle, in: geometry(at: 180), startsAtTop: false)
        #expect(scroll.position.viewID(type: ChatAnchor.self) == .newest && scroll.showsNewest)
        scroll.stands(geometry(at: 600), startsAtTop: false)
        #expect(scroll.position.edge == .bottom && !scroll.showsNewest)
        scroll.stands(geometry(at: 600, high: 1_400), startsAtTop: false)
        #expect(!scroll.showsNewest, "a growing reply is followed silently")
    }

    @Test(arguments: [true, false])
    func aGuessedBottomDoesNotHideTheArrowUntilNewestIsLaidOut(_ oldPageGone: Bool) {
        let scroll = ChatScroll()
        let history = ChatAnchor.history("first")
        scroll.laysOut(ChatOrder(rows: ["first", "last"], groups: ["first": history, "last": .newest]))
        scroll.measures(history, frame: CGRect(x: 0, y: 0, width: 400, height: 800))
        scroll.browse()
        scroll.stands(geometry(at: 200), startsAtTop: false)
        scroll.viewport(CGRect(x: 0, y: 0, width: 400, height: 600))
        scroll.toEnd()
        if oldPageGone { scroll.measures(history, frame: nil) }
        scroll.stands(geometry(at: 600), startsAtTop: false)
        #expect(scroll.showsNewest)
        #expect(scroll.position.viewID(type: ChatAnchor.self) == .newest)
        scroll.measures(.newest, frame: CGRect(x: 0, y: 730, width: 400, height: 400))
        #expect(scroll.showsNewest, "prefetch below the screen is not arrival")
        scroll.measures(.newest, frame: CGRect(x: 0, y: 200, width: 400, height: 400))
        #expect(!scroll.showsNewest)
    }

    @Test func onlyAReaderAtTheEndResumesFollowing() {
        let scroll = ChatScroll()
        let browsing = geometry(at: 200)
        scroll.moves(.interacting, in: browsing, startsAtTop: false)
        scroll.moves(.idle, in: browsing, startsAtTop: false)
        #expect(!scroll.follows)
        scroll.stands(geometry(at: 300), startsAtTop: false)
        #expect(!scroll.follows, "geometry alone isn't a deliberate return")
        scroll.moves(.idle, in: geometry(at: 600), startsAtTop: false)
        #expect(scroll.follows)
    }

    /// The guessed height of the whole can change in the same step, and the
    /// offset with it.
    @Test func theRowsTellWhichWayAFingerMovesThem() {
        let scroll = ChatScroll()
        let row = { (y: CGFloat) in CGRect(x: 0, y: y, width: 400, height: 40) }
        scroll.laysOut(ChatOrder(rows: ["a"]))
        scroll.stands(geometry(at: 200), startsAtTop: false)
        scroll.measures("a", frame: row(300))
        scroll.moves(.interacting, in: geometry(at: 200), startsAtTop: false)
        #expect(scroll.showsPrevious)
        scroll.stands(geometry(at: 600, high: 1_600), startsAtTop: false)
        scroll.measures("a", frame: row(220))
        #expect(!scroll.showsPrevious)
        scroll.measures("a", frame: row(240))
        #expect(scroll.showsPrevious)
        scroll.moves(.idle, in: geometry(at: 580, high: 1_600), startsAtTop: false)
        scroll.measures("a", frame: row(200))
        #expect(scroll.showsPrevious, "nobody moved it")
    }

    @Test func smallCorrectionsDoNotFlashThePreviousControl() {
        let scroll = ChatScroll()
        scroll.laysOut(ChatOrder(rows: ["a", "b"]))
        scroll.viewport(CGRect(x: 0, y: 0, width: 400, height: 600))
        func row(_ id: String, _ y: CGFloat) {
            scroll.measures(id, frame: CGRect(x: 0, y: y, width: 400, height: 100))
        }
        row("a", 0)
        row("b", 100)
        scroll.moves(.interacting, in: geometry(at: 300), startsAtTop: false)
        row("b", 80)
        for y in [-1, 1, -3, -6] { row("a", CGFloat(y)) }
        #expect(scroll.showsPrevious)
        row("a", -8)
        #expect(!scroll.showsPrevious, "small steps in one direction still add up")
        row("a", -7)
        #expect(!scroll.showsPrevious)
        row("a", 0)
        #expect(scroll.showsPrevious)
    }

    /// The guessed heights go on changing while the chat opens.
    @Test func aFingerWhileTheChatOpensIsntPulledBack() {
        let scroll = ChatScroll()
        scroll.stands(geometry(at: 0, high: 3_000), startsAtTop: false)
        #expect(scroll.position.edge == .bottom, "it isn't at the end yet")
        scroll.moves(.interacting, in: geometry(at: 0, high: 3_000), startsAtTop: false)
        for high in [4_000, 9_000, 6_000] as [CGFloat] {
            scroll.stands(geometry(at: 1_000, high: high), startsAtTop: false)
            #expect(scroll.position.edge == nil && !scroll.follows)
        }
        scroll.moves(.idle, in: geometry(at: 1_000, high: 6_000), startsAtTop: false)
        scroll.stands(geometry(at: 1_000, high: 8_000), startsAtTop: false)
        #expect(scroll.position.edge == nil && !scroll.follows)
    }

    /// Nothing tells of it but the geometry.
    @Test func aScrollWithoutAPhaseBrowsesAndComesBack() {
        let scroll = ChatScroll()
        scroll.stands(geometry(at: 600), startsAtTop: false)
        scroll.stands(geometry(at: 300), startsAtTop: false)
        #expect(!scroll.follows && scroll.browses && scroll.showsPrevious)
        #expect(scroll.position.edge == nil, "it isn't pulled back")
        scroll.stands(geometry(at: 400), startsAtTop: false)
        #expect(scroll.browses && !scroll.showsPrevious, "down again")
        scroll.stands(geometry(at: 600), startsAtTop: false)
        #expect(scroll.follows && !scroll.browses)
    }

    @Test func aJumpsLastStepIsNoScrollOfTheReaders() {
        let scroll = ChatScroll()
        scroll.stands(geometry(at: 200), startsAtTop: false)
        scroll.toMessage("a")
        scroll.lands()
        scroll.stands(geometry(at: 240), startsAtTop: false)
        #expect(scroll.showsPrevious)
        scroll.stands(geometry(at: 280), startsAtTop: false)
        #expect(!scroll.showsPrevious, "now it's the reader")
        // Told in time, there's nothing left of it.
        scroll.toMessage("a")
        scroll.stands(geometry(at: 240), startsAtTop: false)
        scroll.lands()
        scroll.stands(geometry(at: 280), startsAtTop: false)
        #expect(!scroll.showsPrevious)
    }

    /// The last steps of an animated scroll are shorter than a point.
    @Test(arguments: [true, false])
    func aScrollWithoutAFingerToTheEndAfterALandingFollowsAgain(_ tellsItEnded: Bool) {
        let scroll = landed()
        for y in [400, 598.5, 599.2, 600] {
            scroll.stands(geometry(at: y), startsAtTop: false)
        }
        if tellsItEnded { scroll.moves(.idle, in: geometry(at: 600), startsAtTop: false) }
        #expect(scroll.follows && !scroll.browses)
    }

    @Test func aScrollWithoutAFingerThatStopsNearTheEndFollowsAgain() {
        let scroll = landed()
        scroll.stands(geometry(at: 570), startsAtTop: false)
        #expect(!scroll.follows, "it may still go on")
        scroll.moves(.idle, in: geometry(at: 570), startsAtTop: false)
        #expect(scroll.follows)
    }

    @Test func aLandingNearTheEndDoesNotFollow() {
        let scroll = ChatScroll()
        scroll.stands(geometry(at: 200), startsAtTop: false)
        scroll.onMeasure = { _ in }
        scroll.toMessage("a")
        scroll.stands(geometry(at: 600), startsAtTop: false)
        scroll.lands()
        scroll.moves(.idle, in: geometry(at: 600), startsAtTop: false)
        #expect(!scroll.follows)
    }

    @Test func aFingerLeavesNoStepOfAJumpOwed() {
        let scroll = ChatScroll()
        scroll.stands(geometry(at: 200), startsAtTop: false)
        scroll.toMessage("a")
        scroll.lands()
        scroll.moves(.interacting, in: geometry(at: 200), startsAtTop: false)
        scroll.stands(geometry(at: 600), startsAtTop: false)
        scroll.moves(.idle, in: geometry(at: 600), startsAtTop: false)
        #expect(scroll.follows)
        scroll.stands(geometry(at: 300), startsAtTop: false)
        #expect(!scroll.follows)
    }

    @Test func goingToTheEndLeavesNoStepOfAJumpOwed() {
        let scroll = ChatScroll()
        scroll.stands(geometry(at: 600), startsAtTop: false)
        scroll.toMessage("a")
        scroll.lands()
        scroll.toEnd()
        scroll.stands(geometry(at: 300), startsAtTop: false)
        #expect(!scroll.follows)
    }

    @Test func theTopIsHeldUntilSomebodyScrollsAway() {
        let scroll = ChatScroll()
        scroll.stands(geometry(at: 400), startsAtTop: false)
        scroll.toTop(isStill: true)
        for y in [200, 0] {
            scroll.stands(geometry(at: CGFloat(y)), startsAtTop: false)
            #expect(scroll.position.edge == .top, "the app goes there")
        }
        scroll.stands(geometry(at: 100), startsAtTop: false)
        #expect(scroll.position.edge == nil && !scroll.showsPrevious)
    }

    /// The new height is told first, and then the move that holds the place.
    @Test(arguments: [true, false])
    func anOlderPageIsNoScroll(_ isSearch: Bool) {
        let scroll = ChatScroll()
        var takeovers = 0
        scroll.viewport(CGRect(x: 0, y: 0, width: 400, height: 600))
        scroll.stands(geometry(at: 600), startsAtTop: false)
        scroll.laysOut(ChatOrder(rows: ["day", "m51", "m52"], began: "m51"))
        scroll.stands(geometry(at: 300), startsAtTop: false)
        scroll.measures("m52", frame: CGRect(x: 0, y: 20, width: 400, height: 40))
        if isSearch { scroll.browse() }
        scroll.onTakeover = { takeovers += 1 }
        scroll.laysOut(ChatOrder(rows: ["day", "m50", "m51", "m52"], began: "m50"))
        scroll.stands(geometry(at: 300, high: 3_200), startsAtTop: false)
        scroll.stands(geometry(at: 2_300, high: 3_200), startsAtTop: false)
        #expect(scroll.showsPrevious && takeovers == 0)
        scroll.stands(geometry(at: 2_400, high: 3_200), startsAtTop: false)
        #expect(!scroll.showsPrevious && takeovers == 1, "now it's the reader")
    }

    @Test func goingBackAfterAnOlderPageIsTheReaders() {
        let scroll = ChatScroll()
        var takeovers = 0
        scroll.viewport(CGRect(x: 0, y: 0, width: 400, height: 600))
        scroll.stands(geometry(at: 300), startsAtTop: false)
        scroll.laysOut(ChatOrder(rows: ["day", "m51"], began: "m51"))
        scroll.measures("m51", frame: CGRect(x: 0, y: 20, width: 400, height: 40))
        scroll.browse()
        scroll.onTakeover = { takeovers += 1 }
        scroll.laysOut(ChatOrder(rows: ["day", "m50", "m51"], began: "m50"))
        scroll.stands(geometry(at: 200), startsAtTop: false)
        #expect(takeovers == 1)
    }

    /// SwiftUI puts the place right in a step of its own.
    @Test func aViewportOfAnotherSizeIsNoScroll() {
        let scroll = ChatScroll()
        scroll.stands(geometry(at: 600), startsAtTop: false)
        scroll.stands(geometry(at: 300), startsAtTop: false)
        #expect(scroll.showsPrevious)
        scroll.stands(geometry(at: 270, view: 500), startsAtTop: false)
        scroll.stands(geometry(at: 300, view: 500), startsAtTop: false)
        #expect(scroll.showsPrevious)
        scroll.stands(geometry(at: 340, view: 500), startsAtTop: false)
        #expect(!scroll.showsPrevious, "now it's the reader")
    }

    /// The step that puts the place right never came: the finger was first.
    @Test func afterAFingerNoStepOfAnotherSizeIsAwaited() {
        let scroll = ChatScroll()
        scroll.stands(geometry(at: 600), startsAtTop: false)
        scroll.stands(geometry(at: 300), startsAtTop: false)
        scroll.stands(geometry(at: 270, view: 500), startsAtTop: false)
        scroll.moves(.interacting, in: geometry(at: 270, view: 500), startsAtTop: false)
        scroll.stands(geometry(at: 250, view: 500), startsAtTop: false)
        scroll.moves(.idle, in: geometry(at: 250, view: 500), startsAtTop: false)
        #expect(scroll.showsPrevious)
        scroll.stands(geometry(at: 300, view: 500), startsAtTop: false)
        #expect(!scroll.showsPrevious, "it's the reader, who comes by the old place")
    }

    @Test func olderMessagesWaitUntilNothingMovesTheChat() async {
        let scroll = ChatScroll()
        await scroll.awaitsOlder()
        for isLeft in [false, true] {
            scroll.moves(.interacting, in: geometry(at: 200), startsAtTop: false)
            var hasCome = false
            let older = Task {
                await scroll.awaitsOlder()
                hasCome = true
            }
            for phase in [ScrollPhase.interacting, .decelerating] {
                scroll.moves(phase, in: geometry(at: 200), startsAtTop: false)
                for _ in 0..<5 { await Task.yield() }
                #expect(!hasCome)
            }
            if isLeft {
                scroll.motion.ends()
            } else {
                scroll.moves(.idle, in: geometry(at: 200), startsAtTop: false)
            }
            await older.value
            #expect(hasCome)
        }
    }

    /// Stands at 200 after a jump that has nothing more to tell.
    private func landed() -> ChatScroll {
        let scroll = ChatScroll()
        scroll.stands(geometry(at: 300), startsAtTop: false)
        scroll.onMeasure = { _ in }
        scroll.toMessage("a")
        scroll.stands(geometry(at: 200), startsAtTop: false)
        scroll.lands()
        return scroll
    }

    @Test func whatMovesByItselfIsNoScroll() {
        // A reply grows, a guess of what's above is corrected, the prompt
        // grows or the keyboard comes, and the last line goes.
        for (now, what) in [
            (geometry(at: 600, high: 1_260), "a reply"), (geometry(at: 500, high: 1_100), "a guess"),
            (geometry(at: 404, high: 1_220), "a preview finishing layout"),
            (geometry(at: 500, view: 300), "the keyboard"), (geometry(at: 560, high: 1_160), "a line"),
        ] {
            let scroll = ChatScroll()
            scroll.stands(geometry(at: 600), startsAtTop: false)
            scroll.stands(now, startsAtTop: false)
            #expect(scroll.follows && !scroll.browses, "\(what)")
        }
    }

    @Test func aCardThatStartsAtItsDescriptionDoesNotJumpToItsEnd() {
        let scroll = ChatScroll()
        scroll.stands(geometry(at: 0), startsAtTop: true)
        #expect(scroll.position.edge == nil)
        #expect(scroll.isNearTop)
        #expect(scroll.faded == 0)
        scroll.stands(geometry(at: 100), startsAtTop: false)
        #expect(scroll.position.edge == .bottom)
        #expect(scroll.faded == 1)
    }

    /// A guess that goes to and fro has kept the app at it for good, all in
    /// one turn (card #251).
    @Test func anEndThatIsntReachedIsLeftForTheNextTurn() async throws {
        let scroll = ChatScroll()
        var jumps = 0
        for step in 0..<20 {
            scroll.position = ScrollPosition(idType: ChatAnchor.self)
            scroll.stands(
                geometry(at: 600, high: step.isMultiple(of: 2) ? 9_000 : 8_000), startsAtTop: false)
            if scroll.position.edge == .bottom { jumps += 1 }
        }
        #expect(jumps == 4)
        try await until { scroll.position.edge == .bottom }
        #expect(scroll.follows)
    }

    @Test func aTransientBottomCannotRestartTheRetryBudgetDuringTabLayout() async {
        let scroll = ChatScroll()
        var jumps = 0
        for _ in 0..<20 {
            scroll.position = ScrollPosition(idType: ChatAnchor.self)
            scroll.stands(geometry(at: 600, high: 1_260), startsAtTop: false)
            if scroll.position.edge == .bottom { jumps += 1 }
            scroll.stands(geometry(at: 600), startsAtTop: false)
        }
        #expect(jumps == 4)
        scroll.position = ScrollPosition(idType: ChatAnchor.self)
        await Task.yield()
        #expect(scroll.position.edge == nil)
    }

    private func geometry(
        at y: CGFloat, high: CGFloat = 1_200, view: CGFloat = 600
    ) -> ScrollGeometry {
        ScrollGeometry(
            contentOffset: CGPoint(x: 0, y: y), contentSize: CGSize(width: 400, height: high),
            contentInsets: .init(), containerSize: CGSize(width: 400, height: view))
    }
}
