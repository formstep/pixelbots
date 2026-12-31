import AppKit
import ForgeWire
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

@MainActor @Suite(.serialized)
struct PreviousPictures {
    @Test func repeatedJumpsFindOnlyYoursAndPageBeforeLanding() async throws {
        let link = HistoryLink(total: 100, yours: [11, 35, 65, 75])
        let demo = try await Demo(link: link)
        let stage = try await stage(demo.session)
        try await stage.scrollUp(by: 300)
        try await expectJump(stage, to: 75)
        #expect(link.older.isEmpty)
        try await expectJump(stage, to: 65)
        #expect(link.older.isEmpty)
        try await expectJump(stage, to: 35)
        #expect(link.older.map(\.before) == [51])
        try await expectJump(stage, to: 11)
        // A full older page does not prove the beginning. Only a deliberate
        // further search can exhaust it and remove the action.
        let beforeEnd = try await stage.heard()
        try #require(beforeEnd.first { $0.label == "To your previous message" }).press()
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label == "No earlier message of yours here." })
        #expect(!heard.contains { $0.label == "To your previous message" })
        #expect(heard.contains { $0.label == "To the newest message" })
        #expect(link.older.map(\.before) == [51, 1])
        #expect(!demo.store.chat(.lead).hasOlder)
    }

    @Test func jumpsCrossBothSidesOfAnOlderPageBoundaryAndReturn() async throws {
        let link = HistoryLink(total: 100, yours: [1, 50, 51])
        let demo = try await Demo(link: link)
        let stage = try await stage(demo.session, .narrow)
        try await stage.scrollUp(by: 300)
        try await expectJump(stage, to: 51)
        #expect(link.older.isEmpty, "the first row of the loaded page is a valid target")
        try await expectJump(stage, to: 50)
        #expect(link.older.map(\.before) == [51], "load before landing on the older page's last row")
        try await expectJump(stage, to: 1)
        #expect(link.older.map(\.before) == [51], "a landing must not start automatic top paging")
        try #require(try await stage.heard().first { $0.label == "To the newest message" }).press()
        let heard = try await stage.heard()
        let last = try #require(heard.first { $0.label == "Message 100." })
        let prompt = try #require(heard.first { $0.role == "AXTextField" })
        #expect(last.frame.minY > Stage.bar && last.frame.maxY < prompt.frame.minY)
        #expect(try stage.picture().has(.text, in: last.frame))
        #expect(!heard.contains { ["To your previous message", "To the newest message"].contains($0.label) })
    }

    @Test func aJumpStopsStreamFollowingAndToNewestResumesIt() async throws {
        let demo = try await Demo(link: HistoryLink(total: 100, yours: [65, 75]))
        let stage = try await stage(demo.session)
        var part = 0
        func writeMore() -> String {
            part += 1
            let marker = "After previous mark \(part)."
            demo.store.take(RunDelta(
                factory: "acme", run: 901, runId: "stream", reply: 0, bot: "lead", channel: "all",
                text: "\n\n" + String(repeating: "Words that make this reply longer. ", count: 45)
                    + "\n\n" + marker))
            return marker
        }
        _ = writeMore()
        _ = try await stage.heard()
        // It's still opening the first time.
        _ = try await stage.heard()
        try await stage.scrollUp(by: 300)
        try await expectJump(stage, to: 75)
        let before = try #require(try await stage.heard().first { $0.label.contains("Message 75.") })
        let newest = writeMore()
        let after = try await stage.heard()
        let stayed = try #require(after.first { $0.label == before.label })
        #expect(abs(stayed.frame.minY - before.frame.minY) < 1)
        try #require(after.first { $0.label == "To the newest message" }).press()
        func expectFollowed(_ marker: String) async throws {
            let heard = try await stage.heard()
            let last = try #require(heard.first { $0.label == marker })
            let prompt = try #require(heard.first { $0.role == "AXTextField" })
            #expect(last.frame.minY > Stage.bar && last.frame.maxY < prompt.frame.minY)
            #expect(!heard.contains { ["To your previous message", "To the newest message"].contains($0.label) })
            #expect(try stage.picture().has(.text, in: last.frame))
        }
        try await expectFollowed(newest)
        try await expectFollowed(writeMore())
    }

    @Test func aDownwardScrollHidesTheButtonWithoutCollapsingItsLane() async throws {
        let demo = try await Demo(link: HistoryLink(total: 100, yours: [65, 75]))
        let stage = try await stage(demo.session)
        try await stage.scrollUp(by: 300)
        try await expectJump(stage, to: 75)
        let before = try #require(try await stage.heard().first { $0.label.contains("Message 75.") })
        // A negative distance uses the same live-scroll notifications in
        // Stage, in the downward direction, without changing its helpers.
        try await stage.scrollUp(by: -80)
        let down = try await stage.heard()
        #expect(!down.contains { $0.label == "To your previous message" })
        let moved = try #require(down.first { $0.label == before.label })
        #expect(abs(moved.frame.minY - before.frame.minY + 80) < 1)
        #expect(down.contains { $0.label == "To the newest message" })
        try await stage.scrollUp(by: 80)
        #expect(try await stage.heard().contains { $0.label == "To your previous message" })
    }

    @Test func aJumpPreservesTheDraftCursorAndWritingFocus() async throws {
        let demo = try await Demo(link: HistoryLink(total: 100, yours: [65, 75]))
        let chat = demo.store.chat(.lead)
        chat.draft = "Keep this draft and its insertion point"
        let stage = try await stage(demo.session, .dark.with { $0.foot = Setting.keyboard })
        try await stage.write()
        let editor = try #require(stage.draftEditor)
        editor.setSelectedRange(NSRange(location: 5, length: 0))
        try await stage.scrollUp(by: 300)
        try await expectJump(stage, to: 75)
        #expect(chat.draft == "Keep this draft and its insertion point")
        #expect(stage.draftEditor === editor)
        #expect(editor.selectedRange() == NSRange(location: 5, length: 0))
        #expect(try await stage.heard().contains {
            $0.role == "AXTextField" && $0.value == chat.draft
        })
    }

    @Test func writingWithoutAReadableLineSuppressesBothPositionalControls() async throws {
        let demo = try await Demo(link: HistoryLink(total: 100, yours: [65, 75]))
        let chat = demo.store.chat(.lead)
        // The way to the newest message floats and the chat's name is in the
        // bar, so only a small screen has no room left over a full prompt.
        let setting = Setting.narrow.with { $0.foot = Setting.keyboard }
        let stage = try await stage(demo.session, setting)
        try await stage.write()
        try await stage.scrollUp(by: 300)
        let browsing = try await stage.heard()
        try #require(browsing.contains { $0.label == "To your previous message" },
                     "\(browsing.map { ($0.label, $0.frame) })")
        let editor = try #require(stage.draftEditor)
        chat.draft = String(repeating: "A line in the draft\n", count: 12)
        let heard = try await stage.heard()
        #expect(stage.draftEditor === editor)
        #expect(!heard.contains { ["To your previous message", "To the newest message"].contains($0.label) })
        #expect(!heard.contains { $0.label.hasPrefix("Message ") })
        #expect(heard.contains { $0.role == "AXTextField" && $0.value == chat.draft })
        try stage.picture().keep("previous-no-readable-room")
        chat.draft = ""
        let restored = try await stage.heard()
        #expect(stage.draftEditor === editor)
        #expect(restored.contains { $0.label == "To your previous message" })
        #expect(restored.contains { $0.label == "To the newest message" })
    }

    @Test(arguments: [Setting.dark, .light, .largest, .narrow])
    func theCapsuleAndBothEndsHaveTheirOwnRoom(_ setting: Setting) async throws {
        let demo = try await Demo(link: HistoryLink(total: 100, yours: [65, 75]))
        let stage = try await stage(demo.session, setting)
        try await stage.scrollUp(by: 300)
        try await expectJump(stage, to: 75)
        let heard = try await stage.heard()
        let up = try #require(heard.first { $0.label == "To your previous message" })
        let down = try #require(heard.first { $0.label == "To the newest message" })
        let prompt = try #require(heard.first { $0.role == "AXTextField" })
        #expect(up.frame.minY >= Stage.bar + setting.head - Stage.statusBar)
        #expect(up.frame.width >= Space.tap && up.frame.height >= Space.tap)
        // The prompt's outline stands over its first line of words.
        let outline = prompt.frame.minY - Fixed.promptWords - (Fixed.prompt - Space.tap) / 2
        #expect(abs(outline - down.frame.maxY - Space.m) < 1, "\(down.frame) over \(outline)")
        let picture = try stage.picture()
        let foot = CGRect(x: down.frame.minX, y: down.frame.midY + Space.xs, width: Space.tap, height: Space.s)
        #expect(picture.has(.text, in: foot, setting.scheme), "the arrow's lower half isn't faded")
        try picture.keep("previous-landed-\(setting.name)")
        down.press()
        let newest = try await stage.heard()
        #expect(!newest.contains { ["To your previous message", "To the newest message"].contains($0.label) })
        #expect(newest.contains { $0.label == "Message 100." })
    }

    @Test(arguments: [
        (Place.factorysChat, "all"), (.chat("shop"), "shop"), (.card(83), "#83"),
    ])
    func everyChatJumpsAndReturns(_ context: (place: Place, channel: String)) async throws {
        let demo = try await Demo(link: HistoryLink(total: 100, yours: [65, 75], channel: context.channel))
        let stage = try await stage(demo.session, place: context.place)
        try await stage.scrollUp(by: 300)
        try await expectJump(stage, to: 75)
        try await expectJump(stage, to: 65)
        let heard = try await stage.heard()
        try #require(heard.first { $0.label == "To the newest message" }).press()
        let newest = try await stage.heard()
        #expect(!newest.contains { ["To your previous message", "To the newest message"].contains($0.label) })
        #expect(newest.contains { $0.label == "Message 100." })
    }

    /// It's many times as high as SwiftUI guessed from the others, wherever it
    /// stands.
    @Test(arguments: [Setting.dark, .narrow], [51, 55, 61, 65, 69, 73, 77, 81, 83, 91])
    func aChatWithALongMessageOfYoursOpensAtItsLastLine(_ setting: Setting, _ long: Int) async throws {
        let demo = try await Demo(link: HistoryLink(total: 100, yours: [long], long: [long]))
        try await expectAtEnd(try await stage(demo.session, setting), setting, "Message 100.")
    }

    /// What a card asks for stands over all its messages.
    @Test(arguments: [15, 21, 25, 29, 35, 43])
    func aCardWithALongDescriptionOfYoursOpensAtItsLastLine(_ count: Int) async throws {
        let said = (1...count).map { """
            {"seq": \($0), "id": "m\($0)", "channel": "#83", "ts_ms": 1798109000000, "author": "developer",
             "author_kind": "bot", "text": "Message \($0)."}
            """ }
        let asks = "Asked for." + String(repeating: "\\n\\nMore of a long message.", count: 600)
        let link = StagedLink(answers: [
            .cardShow: """
            {"card": {"number": 83, "column": "in_progress", "title": "Semicolons, not commas",
                      "project": "shop", "priority": "normal", "assignee": {"bot": "developer"},
                      "description": "\(asks)",
                      "created_at_ms": 1798100000000, "updated_at_ms": 1798109000000,
                      "run": {"number": 151, "bot": "developer", "status": "completed"}},
             "description_by": "you"}
            """,
            .channelHistory: "[\(said.joined(separator: ","))]", .approvalList: "[]", .runList: "[]",
        ], isWriting: false)
        let demo = try await Demo(link: link)
        try await expectAtEnd(
            try await stage(demo.session, place: .card(83)), .dark, "Message \(count).")
    }

    private func expectAtEnd(_ stage: Stage, _ setting: Setting, _ label: String) async throws {
        let heard = try await stage.heard()
        let prompt = try #require(heard.first { $0.role == "AXTextField" })
        let last = try #require(heard.first { $0.label == label }, "\(heard.map { ($0.label, $0.frame) })")
        let bar = setting.head + Stage.bar - Stage.statusBar
        #expect(last.frame.minY > bar && last.frame.maxY < prompt.frame.minY)
    }

    /// The rows over the newest are made as you come to them, and among them
    /// is a message far higher than the others.
    @Test(arguments: [true, false])
    func whoeverScrollsUpToALongMessageOfYoursStaysThere(_ byFinger: Bool) async throws {
        let demo = try await Demo(link: HistoryLink(total: 100, yours: [83], long: [83]))
        let stage = try await stage(demo.session)
        try await stage.scrollUp(by: 200, byFinger: byFinger)
        for step in 1...3 {
            let before = try #require(try await stage.heard().first {
                $0.label.hasPrefix("Message ") && $0.frame.minY > 200
            })
            try await stage.scrollUp(by: 200, byFinger: byFinger)
            let after = try #require(try await stage.heard().first { $0.label == before.label })
            #expect(abs(after.frame.minY - before.frame.minY - 200) < 1, "step \(step): \(before.label)")
        }
        for _ in 1...3 { try await stage.scrollUp(by: 500, byFinger: byFinger) }
        let there = try await stage.heard()
        #expect(there.contains { $0.label == "More of a long message." && $0.frame.minY > 300 })
        #expect(there.contains { $0.label == "To the newest message" })
        // Nor does what's written meanwhile take you back.
        let read = CGRect(x: 0, y: 200, width: Setting.dark.screen.width, height: 400)
        let place = try stage.picture()
        demo.store.take(RunDelta(
            factory: "acme", run: 901, runId: "stream", reply: 0, bot: "lead", channel: "all",
            text: String(repeating: "Words that make this reply longer. ", count: 45)))
        _ = try await stage.heard()
        #expect(try stage.picture().looksLike(place, in: read))
    }

    /// It's laid out in pieces, and looks like one bubble.
    @Test(arguments: [Setting.dark, .narrow])
    func aLongMessageOfYoursLooksLikeOneBubble(_ setting: Setting) async throws {
        let demo = try await Demo(link: HistoryLink(total: 100, yours: [75], long: [75]))
        let stage = try await stage(demo.session, setting)
        try await stage.scrollUp(by: 300)
        try #require(try await stage.heard().first { $0.label == "To your previous message" }).press()
        for step in 0..<4 {
            let heard = try await stage.heard()
            let words = heard.filter { $0.label == "More of a long message." && $0.frame.minY > 250 }
            let first = try #require(words.first)
            let down = try #require(heard.first { $0.label == "To the newest message" })
            // Between the bubble's edge and its words, from the first of them
            // to over the way to the newest message.
            let side = CGRect(
                x: first.frame.minX - Space.l + 1, y: first.frame.minY, width: Space.l - 2,
                height: down.frame.minY - Space.m - Space.xxl - first.frame.minY)
            let picture = try stage.picture()
            #expect(picture.isOnly(.raised, in: side), "step \(step)")
            #expect(words.allSatisfy { $0.frame.minX == first.frame.minX })
            try picture.keep("previous-long-\(step)-\(setting.name)")
            try await stage.scrollUp(by: -333.25)
        }
    }

    /// One that's cut is heard in parts, and a jump still begins at its first.
    @Test(arguments: [Setting.dark, .narrow])
    func aJumpLandsOnTheBeginningOfAMessageThatIsCut(_ setting: Setting) async throws {
        let demo = try await Demo(link: HistoryLink(total: 100, yours: [65, 75], long: [65]))
        let stage = try await stage(demo.session, setting)
        try await stage.scrollUp(by: 300)
        try await expectJump(stage, to: 75)
        try #require(try await stage.heard().first { $0.label == "To your previous message" }).press()
        let heard = try await stage.heard()
        let button = try #require(heard.last { $0.label.hasPrefix("To your previous message") })
        let bubble = try #require(
            heard.first { $0.label.hasPrefix("You, ") }, "\(heard.map { ($0.label, $0.frame) })")
        let first = try #require(heard.first { $0.label == "Message 65." })
        #expect(abs(bubble.frame.minY - button.frame.maxY - Space.s) < 1, "\(bubble.frame)")
        #expect(first.frame.minY >= bubble.frame.minY && first.frame.maxY < bubble.frame.minY + Space.tap)
    }

    @Test func aCardsHeadGoesToTheTopAfterAJumpNearIt() async throws {
        let demo = try await Demo(link: HistoryLink(total: 20, yours: [2], channel: "#83"))
        let stage = try await stage(demo.session, place: .card(83))
        try await stage.scrollUp(by: 300)
        try await expectJump(stage, to: 2)
        let heard = try await stage.heard()
        let head = try #require(
            heard.first { $0.role == "AXButton" && $0.label.contains("Semicolons, not commas") },
            "\(heard.map { ($0.role, $0.label) })")
        head.press()
        let top = try await stage.heard()
        let first = try #require(top.first { $0.label == "Message 1." })
        let asks = try #require(top.first { $0.label.hasPrefix("The export writes semicolons between") })
        #expect(asks.frame.minY > head.frame.maxY && asks.frame.maxY < first.frame.minY)
    }

    @Test func aScrollThatIsNoFingersStaysAfterAJump() async throws {
        let demo = try await Demo(link: HistoryLink(total: 100, yours: [65, 75]))
        let stage = try await stage(demo.session)
        try await stage.scrollUp(by: 300)
        try await expectJump(stage, to: 75)
        let before = try #require(try await stage.heard().first { $0.label == "Message 80." })
        // VoiceOver and the system move the list without a live scroll.
        #expect(abs(try await stage.scroll(by: 120) - 120) < 1)
        let after = try #require(try await stage.heard().first { $0.label == "Message 80." })
        #expect(abs(before.frame.minY - after.frame.minY - 120) < 1)
    }

    @Test func draggingUpAfterALandingNearTheTopReadsWhatIsBefore() async throws {
        let link = HistoryLink(total: 100, yours: [11, 51])
        let demo = try await Demo(link: link)
        let stage = try await stage(demo.session)
        try await stage.scrollUp(by: 300)
        try await expectJump(stage, to: 51)
        #expect(link.older.isEmpty)
        let before = try #require(try await stage.heard().first { $0.label == "Message 53." })
        try await stage.scrollUp(by: 20)
        #expect(link.older.first?.before == 51)
        // The day moved up to the older ones. The messages it stood over are
        // where the finger left them.
        let heard = try await stage.heard()
        let after = try #require(
            heard.first { $0.label == before.label }, "\(heard.map { ($0.label, $0.frame.minY) })")
        #expect(abs(after.frame.minY - before.frame.minY - 20) < 1, "\(before.frame) \(after.frame)")
        #expect(heard.contains { $0.label == "To your previous message" }, "holding it is no scroll")
    }

    @Test(arguments: [100, -100])
    func aScrollThatIsNoFingersEndsTheSearch(_ points: Int) async throws {
        let link = HistoryLink(total: 100, yours: [35])
        let demo = try await Demo(link: link)
        let stage = try await stage(demo.session)
        try await stage.scrollUp(by: 500)
        link.hold()
        try #require(try await stage.heard().first { $0.label == "To your previous message" }).press()
        try await until { link.isHolding }
        try await stage.scrollUp(by: CGFloat(points), byFinger: false)
        let scrolled = try await stage.heard()
        let read = try #require(scrolled.first { $0.label.hasPrefix("Message ") && $0.frame.minY > 300 })
        link.release()
        try await until { !demo.store.chat(.lead).isReadingOlder }
        let heard = try await stage.heard()
        let stayed = try #require(heard.first { $0.label == read.label }, "\(heard.map(\.label))")
        #expect(abs(stayed.frame.minY - read.frame.minY) < 1)
    }

    @Test func olderPagesLoadAgainOnceAScrollThatIsNoFingersLeavesTheResult() async throws {
        let link = HistoryLink(total: 600, yours: [])
        let demo = try await Demo(link: link)
        let stage = try await stage(demo.session)
        try await stage.scrollUp(by: 300)
        try #require(try await stage.heard().first { $0.label == "To your previous message" }).press()
        // Pages that come while it looks are no scroll, and don't end it.
        #expect(try await stage.heard().contains { $0.label == "None in 250 older messages." })
        #expect(link.older.count == 5)
        for _ in 0..<3 { try await stage.scrollUp(by: 100_000, byFinger: false) }
        #expect(link.older.count > 5)
        #expect(!(try await stage.heard().contains { $0.label == "None in 250 older messages." }))
    }

    @Test func aCardThatFitsReadsItsOlderMessages() async throws {
        // What an ended run wrote on its way is one reply with a fold.
        let link = HistoryLink(total: 60, yours: [5], channel: "#79", run: "01JFW6ZK3T0000000000000141")
        let demo = try await Demo(link: link)
        let stage = try await stage(demo.session, place: .card(79))
        let heard = try await stage.heard()
        #expect(link.older.map(\.before) == [11])
        #expect(heard.contains { $0.label.contains("Message 5.") }, "\(heard.map(\.label))")
        #expect(heard.contains { $0.label == "Message 60." })
    }

    @Test func aSearchThatFindsNothingLeavesWhatYouReadInItsPlace() async throws {
        let demo = try await Demo(link: HistoryLink(total: 80, yours: []))
        let stage = try await stage(demo.session)
        try await stage.scrollUp(by: 300)
        let browsing = try await stage.heard()
        let read = try #require(browsing.first { $0.label == "Message 72." }, "\(browsing.map(\.label))")
        try #require(browsing.first { $0.label == "To your previous message" }).press()
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label == "No earlier message of yours here." })
        let stayed = try #require(heard.first { $0.label == read.label })
        #expect(abs(stayed.frame.minY - read.frame.minY) < 1)
    }

    /// Each page takes a moment, as from a Mac.
    @Test func aSearchThroughManyPagesLeavesWhatYouReadInItsPlace() async throws {
        let link = HistoryLink(total: 600, yours: [])
        let demo = try await Demo(link: link)
        let stage = try await stage(demo.session)
        try await stage.scrollUp(by: 300)
        let browsing = try await stage.heard()
        let read = try #require(browsing.first { $0.label == "Message 592." }, "\(browsing.map(\.label))")
        link.hold()
        try #require(browsing.first { $0.label == "To your previous message" }).press()
        for page in 1...5 {
            try await until { link.older.count == page && link.isHolding }
            try await stage.settle()
            link.release()
            if page < 5 { link.hold() }
        }
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label == "None in 250 older messages." })
        // Nor does the line of what came of it, which stands over them.
        let stayed = try #require(heard.first { $0.label == read.label })
        #expect(abs(stayed.frame.minY - read.frame.minY) < 1)
    }

    @Test(arguments: [Setting.dark, .light])
    func theCapsuleIsFaintWhileItLooks(_ setting: Setting) async throws {
        let link = HistoryLink(total: 100, yours: [35])
        let demo = try await Demo(link: link)
        let stage = try await stage(demo.session, setting)
        try await stage.scrollUp(by: 300)
        let ready = try #require(try await stage.heard().first { $0.label == "To your previous message" })
        #expect(try stage.picture().has(.text, in: ready.frame, setting.scheme))
        link.hold()
        ready.press()
        let looking = try #require(try await stage.heard().first { $0.label == "To your previous message" })
        #expect(!looking.isOn)
        let picture = try stage.picture()
        #expect(!picture.has(.text, in: looking.frame, setting.scheme), "off is 40%")
        try picture.keep("previous-looking-\(setting.name)")
        link.release()
    }

    /// A bot wrote it, as it does most.
    private static let asksFor = "The export writes semicolons between"

    @Test(arguments: [true, false])
    func aCardsHeadKeepsTheDescriptionInViewWhenOlderMessagesCome(_ isStill: Bool) async throws {
        let link = HistoryLink(total: 100, yours: [75], channel: "#83")
        let demo = try await Demo(link: link)
        let stage = try await stage(demo.session, .dark.with { $0.isStill = isStill }, place: .card(83))
        let head = try #require(try await stage.heard().first {
            $0.role == "AXButton" && $0.label.contains("Semicolons, not commas")
        })
        head.press()
        // An animated scroll doesn't move in a window that's never shown: the
        // chat is at its top once it's over, and until then nothing changes.
        // Asked for isn't come: the first message is there once they have.
        try await until { demo.store.chat(.card(83)).messages.first?.seq == 1 }
        let heard = try await stage.heard()
        #expect(link.older.first?.before == 51)
        let asks = try #require(
            heard.first { $0.label.hasPrefix(Self.asksFor) }, "\(heard.map { ($0.label, $0.frame) })")
        #expect(asks.frame.minY > head.frame.maxY && asks.frame.maxY < 500)
        #expect(heard.contains { $0.label == "Message 1." })
    }

    @Test func aDescriptionYouScrolledToStaysWhenALateOlderPageComes() async throws {
        let link = HistoryLink(total: 100, yours: [75], channel: "#83")
        let demo = try await Demo(link: link)
        let stage = try await stage(demo.session, place: .card(83))
        link.hold()
        // Lazy rows' heights are guessed until they're there.
        for _ in 0..<3 { try await stage.scrollUp(by: 100_000) }
        try #require(link.isHolding)
        let before = try #require(try await stage.heard().first { $0.label.hasPrefix(Self.asksFor) })
        link.release()
        try await until { demo.store.chat(.card(83)).messages.first?.seq == 1 }
        let heard = try await stage.heard()
        let after = try #require(
            heard.first { $0.label == before.label }, "\(heard.map { ($0.label, $0.frame) })")
        #expect(abs(after.frame.minY - before.frame.minY) < 1)
    }

    @Test func tryAgainReadsTheOlderMessagesOfAChatThatFits() async throws {
        let link = HistoryLink(total: 60, yours: [5], channel: "#79", run: "01JFW6ZK3T0000000000000141")
        link.fail(before: 11, words: "the factory is being loaded again; try in a moment")
        let demo = try await Demo(link: link)
        let stage = try await stage(demo.session, place: .card(79))
        let failed = try await stage.heard()
        #expect(link.older.map(\.before) == [11], "it doesn't ask again by itself")
        let retry = try #require(failed.first { $0.label == "Try again" }, "\(failed.map(\.label))")
        link.fail(before: nil, words: nil)
        retry.press()
        try await until { demo.store.chat(.card(79)).messages.first?.seq == 1 }
        #expect(try await stage.heard().contains { $0.label.contains("Message 5.") })
    }

    @Test(arguments: [100, 300, 700])
    func aScrollThatIsNoFingersLeavesTheNewestMessage(_ points: Int) async throws {
        let demo = try await Demo(link: HistoryLink(total: 100, yours: [65, 75]))
        let stage = try await stage(demo.session)
        let newest = try #require(try await stage.heard().first { $0.label == "Message 100." })
        try await stage.scrollUp(by: CGFloat(points), byFinger: false)
        let away = try await stage.heard()
        #expect(away.contains { $0.label == "To your previous message" }, "\(away.map(\.label))")
        #expect(away.contains { $0.label == "To the newest message" })
        // The lane takes its room over the messages.
        if let moved = away.first(where: { $0.label == newest.label }) {
            let down = CGFloat(points) + Space.tap + Space.s
            #expect(abs(moved.frame.minY - newest.frame.minY - down) < 1)
        }
        // And back, the same way. The lane took its room, and gives it back;
        // the way to the newest message floats, and takes none.
        try await stage.scrollUp(by: -CGFloat(points) - Space.tap - Space.s, byFinger: false)
        let back = try await stage.heard()
        #expect(!back.contains { ["To your previous message", "To the newest message"].contains($0.label) })
        demo.store.take(RunDelta(
            factory: "acme", run: 901, runId: "stream", reply: 0, bot: "lead", channel: "all",
            text: String(repeating: "Words that make this reply longer. ", count: 45) + "\n\nThe end."))
        let followed = try await stage.heard()
        let prompt = try #require(followed.first { $0.role == "AXTextField" })
        #expect(try #require(followed.first { $0.label == "The end." }).frame.maxY < prompt.frame.minY)
    }

    /// With motion, as most people have it: a jump goes at once all the same.
    @Test func jumpsLandWithMotionOnToo() async throws {
        let link = HistoryLink(total: 100, yours: [35, 65, 75])
        let demo = try await Demo(link: link)
        let stage = try await stage(demo.session, .dark.with { $0.isStill = false })
        try await stage.scrollUp(by: 300)
        for number in [75, 65, 35] { try await expectJump(stage, to: number) }
        #expect(link.older.map(\.before) == [51])
        try #require(try await stage.heard().first { $0.label == "To the newest message" }).press()
        let newest = try await stage.heard()
        #expect(!newest.contains { ["To your previous message", "To the newest message"].contains($0.label) })
        let prompt = try #require(newest.first { $0.role == "AXTextField" })
        #expect(try #require(newest.first { $0.label == "Message 100." }).frame.maxY < prompt.frame.minY)
    }

    /// Nothing covers a message at the lane: it passes behind it and is seen.
    @Test(arguments: [Setting.dark, .light])
    func aMessageCutByTheLanePassesBehindIt(_ setting: Setting) async throws {
        let demo = try await Demo(link: HistoryLink(total: 100, yours: [65, 75]))
        let stage = try await stage(demo.session, setting)
        try await stage.scrollUp(by: 300)
        let browsing = try await stage.heard()
        let button = try #require(browsing.first { $0.label == "To your previous message" })
        let top = button.frame.maxY + Space.s
        let cut = try #require(browsing.first {
            $0.label.hasPrefix("Message ") && $0.frame.minY > top + Space.l
        }, "\(browsing.map { ($0.label, $0.frame) })")
        // Up last, so that the button is there too.
        try await stage.scrollUp(by: top - cut.frame.midY - 40)
        try await stage.scrollUp(by: 40)
        let there = try #require(try await stage.heard().first { $0.label == cut.label })
        try #require(abs(there.frame.midY - top) < 1)
        let picture = try stage.picture()
        let band = { CGRect(x: cut.frame.minX, y: $0, width: cut.frame.width, height: Space.s) }
        #expect(picture.has(.text, in: band(top), setting.scheme), "under the lane it has its full color")
        #expect(picture.has(.text, in: band(top - Space.s), setting.scheme), "and behind it too")
        try picture.keep("previous-cut-\(setting.name)")
    }

    private func expectJump(_ stage: Stage, to number: Int) async throws {
        let heard = try await stage.heard()
        let button = try #require(heard.first { $0.label == "To your previous message" },
                                  "\(heard.map { ($0.label, $0.frame) })")
        try #require(button.role == "AXButton" && button.isOn)
        button.press()
        let after = try await stage.heard()
        let target = try #require(after.first { $0.label.contains("Message \(number).") },
                                  "target \(number): \(after.map { ($0.label, $0.frame) })")
        let head = after.first { $0.label == "To your previous message" }?.frame.maxY
            ?? button.frame.maxY
        // The lane's foot is `space-s`: the capsule floats close over it.
        #expect(target.frame.minY >= head + Space.s - Space.hair)
        #expect(target.frame.minY <= head + Space.s + Space.s)
    }

    private func stage(
        _ session: Session, _ setting: Setting = .dark, place: Place = .factorysChat
    ) async throws -> Stage {
        let whereabouts = Whereabouts()
        whereabouts.tap(.chats)
        return try await Stage(
            PushedScreen(session: session, place: place, tab: .chats), of: session,
            setting, whereabouts, at: place)
    }
}
