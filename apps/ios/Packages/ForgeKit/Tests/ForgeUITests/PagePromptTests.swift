import ForgeStore
import ForgeWire
import SwiftUI
import Testing

@testable import ForgeText
@testable import ForgeUI

/// A page's own prompt: its words say what the page shows, and stay with it.
@MainActor struct PagePromptTests {
    @Test func whatYouWriteNamesThePage() {
        #expect(Subject.card(85).whole("skip this") == "#85 skip this")
        #expect(Subject.card(85).whole("skip #85") == "skip #85")
        #expect(Subject.card(8).whole("like #85") == "#8 like #85")
        for text in ["#85abc", "run #85", "`#85`", "#1 #2 #3 #4 #5 #85"] {
            #expect(Subject.card(85).whole(text) == "#85 \(text)")
        }
        #expect(Subject.project("shop").whole("pause it") == "About shop: pause it")
        for command in ["/usage", "!ls"] {
            #expect(Subject.card(85).whole(command) == command)
            #expect(Subject.project("shop").whole(command) == command)
        }
    }

    @Test func aNameInCodeStaysAsleep() {
        let code = "```\n@qa go on\n```"
        #expect(Subject.card(85).whole(code) == "#85\n\(code)")
        #expect(Subject.project("shop").whole(code) == "About shop:\n\(code)")
    }

    @Test func beginningAReplyLeavesTheDraftsCodeAlone() async throws {
        let demo = try await Demo()
        let at = Whereabouts()
        let chat = demo.store.chat(.lead)
        let code = "```\n@qa go\n```"
        at.write(about: 83, in: demo.store)
        #expect(chat.draft == "#83 ")
        chat.draft = code
        at.write(about: 83, in: demo.store)
        at.write(about: 83, in: demo.store)
        #expect(chat.draft == "#83\n\(code)")
        #expect(chat.outgoing.isEmpty && demo.store.answers.taken == 0)
    }

    @Test(arguments: [Writer.Target.about(.card(83)), .bot("backend-developer"), .page()])
    func whatWasRefusedWaitsInTheFactoryItWasWrittenIn(target: Writer.Target) async throws {
        let link = StagedLink(held: [.channelPost], isWriting: false)
        link.refuse(.channelPost, "not now")
        let demo = try await Demo(link: link)
        let at = Whereabouts()
        at.show(demo.store.id)
        let own: Bool = if case .page = target { false } else { true }
        let words = { (factory: String) in own ? at[draftFor: target, in: factory] : at[draftIn: factory] }
        if own { at[draftFor: target, in: demo.store.id] = "skip this" } else { at.draft = "skip this" }
        let dock = Dock(
            hint: .aboutThis, writer: Writer(demo.store, target), room: 600, head: 0,
            hasSafeFoot: true, isRaised: .constant(false))
        let stage = try await Stage(dock, of: demo.session, .dark, at)
        try #require(try await stage.heard().first { $0.label == "Send" && $0.isOn }).press()
        try await until { link.calls.contains(.channelPost) && words(demo.store.id).isEmpty }
        at.show("other")
        link.release(.channelPost)
        try await until { words(demo.store.id) == "skip this" }
        #expect(words("other").isEmpty && at.draft.isEmpty)
    }

    @Test func aDraftNeverFollowsToAnotherPage() {
        let at = Whereabouts()
        at[draftFor: .about(.card(85)), in: "acme"] = "skip this"
        #expect(at[draftFor: .about(.card(86)), in: "acme"].isEmpty)
        #expect(at[draftFor: .about(.project("shop")), in: "acme"].isEmpty)
        #expect(at[draftFor: .about(.card(85)), in: "acme"] == "skip this")
        #expect(at[draftFor: .about(.card(85)), in: "other"].isEmpty)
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
