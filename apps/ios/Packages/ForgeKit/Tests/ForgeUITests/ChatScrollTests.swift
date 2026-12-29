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

    private func geometry(at y: CGFloat) -> ScrollGeometry {
        ScrollGeometry(
            contentOffset: CGPoint(x: 0, y: y), contentSize: CGSize(width: 400, height: 1_200),
            contentInsets: .init(), containerSize: CGSize(width: 400, height: 600))
    }
}
