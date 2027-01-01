import ForgeStore
import ForgeWire
import Foundation
import Testing

@testable import ForgeText
@testable import ForgeUI

/// A page's own prompt: its words say what the page shows, and stay with it.
@MainActor struct PagePromptTests {
    @Test func whatYouWriteNamesThePage() {
        #expect(Subject.card(85).whole("skip this") == "#85 skip this")
        #expect(Subject.card(85).whole("skip #85") == "skip #85")
        #expect(Subject.card(8).whole("like #85") == "#8 like #85")
        #expect(Subject.project("shop").whole("pause it") == "About shop: pause it")
        for command in ["/usage", "!ls"] {
            #expect(Subject.card(85).whole(command) == command)
            #expect(Subject.project("shop").whole(command) == command)
        }
    }

    @Test func aDraftNeverFollowsToAnotherPage() {
        let at = Whereabouts()
        at[draftFor: .about(.card(85))] = "skip this"
        #expect(at[draftFor: .about(.card(86))].isEmpty)
        #expect(at[draftFor: .about(.project("shop"))].isEmpty)
        #expect(at[draftFor: .about(.card(85))] == "skip this")
    }

    @Test func theRingShowsTheLimitNearestItsEnd() {
        let line = { (name: String, percent: Int?) in
            LimitsPart.Line(name: name, percent: percent)
        }
        let lines = [line("Session", 47), line("Week", 99), line("Other", nil)]
        #expect(LimitsPart.nearest(lines)?.name == "Week")
        #expect(LimitsPart.nearest([line("Other", nil)]) == nil)
    }
}
