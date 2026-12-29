import SwiftUI
import Testing

@testable import ForgeUI

@MainActor
struct ChatScrollTests {
    @Test func aMessageJumpStopsFollowingBeforeGeometryChanges() {
        let scroll = ChatScroll()
        scroll.toMessage("your-message", isStill: true)
        #expect(!scroll.follows)
        #expect(scroll.position.viewID(type: String.self) == "your-message")
        // The bottom moves away when a reply grows. It cannot replace the
        // target with an unsolicited return to newest.
        scroll.stands(geometry(at: 200), startsAtTop: false)
        #expect(!scroll.isAtEnd)
        #expect(scroll.position.viewID(type: String.self) == "your-message")
        scroll.toEnd(isStill: true)
        #expect(scroll.follows)
        #expect(scroll.position.edge == .bottom)
    }

    @Test func aGroupCanBeVisitedAgainAfterARowJump() {
        let scroll = ChatScroll()
        let group = ChatAnchor.history("group-end")
        scroll.toMessage(group, isStill: true)
        #expect(scroll.position.viewID(type: ChatAnchor.self) == group)
        scroll.toMessage("message", isStill: true)
        #expect(scroll.position.viewID(type: String.self) == "message")
        // The screen interleaves group and row destinations, and can visit
        // the same group again after a prepend. Each keeps its own identity.
        scroll.toMessage(group, isStill: true)
        #expect(scroll.position.viewID(type: ChatAnchor.self) == group)
        #expect(scroll.position.viewID(type: String.self) == nil)
        #expect(!scroll.follows)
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
        scroll.toMessage("a", isStill: true)
        scroll.lands()
        scroll.stands(geometry(at: 240), startsAtTop: false)
        #expect(scroll.showsPrevious)
        scroll.stands(geometry(at: 280), startsAtTop: false)
        #expect(!scroll.showsPrevious, "now it's the reader")
        // Told in time, there's nothing left of it.
        scroll.toMessage("a", isStill: true)
        scroll.stands(geometry(at: 240), startsAtTop: false)
        scroll.lands()
        scroll.stands(geometry(at: 280), startsAtTop: false)
        #expect(!scroll.showsPrevious)
    }

    @Test func whatMovesByItselfIsNoScroll() {
        // A reply grows, a guess of what's above is corrected, the prompt
        // grows or the keyboard comes, and the last line goes.
        for (now, what) in [
            (geometry(at: 600, high: 1_260), "a reply"), (geometry(at: 500, high: 1_100), "a guess"),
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

    private func geometry(
        at y: CGFloat, high: CGFloat = 1_200, view: CGFloat = 600
    ) -> ScrollGeometry {
        ScrollGeometry(
            contentOffset: CGPoint(x: 0, y: y), contentSize: CGSize(width: 400, height: high),
            contentInsets: .init(), containerSize: CGSize(width: 400, height: view))
    }
}
