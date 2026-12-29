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
        let link = HistoryLink(total: 100, yours: [51])
        let demo = try await Demo(link: link)
        let stage = try await stage(demo.session)
        try await stage.scrollUp(by: 300)
        try await expectJump(stage, to: 51)
        #expect(link.older.isEmpty)
        let before = try #require(try await stage.heard().first { $0.label == "Message 53." })
        try await stage.scrollUp(by: 20)
        #expect(link.older.first?.before == 51)
        // The day moved up to the older ones. The message it stood over is at
        // the top, so what you read moved by less than that line.
        let heard = try await stage.heard()
        let after = try #require(
            heard.first { $0.label == before.label }, "\(heard.map { ($0.label, $0.frame.minY) })")
        #expect(abs(after.frame.minY - before.frame.minY) < 1, "\(before.frame) \(after.frame)")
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
        #expect(target.frame.minY >= head + Space.m - Space.hair)
        #expect(target.frame.minY <= head + Space.m + Space.s)
    }

    private func stage(
        _ session: Session, _ setting: Setting = .dark, place: Place = .factorysChat
    ) async throws -> Stage {
        let whereabouts = Whereabouts()
        whereabouts.tap(.bots)
        return try await Stage(
            PushedScreen(session: session, place: place, tab: .bots), of: session,
            setting, whereabouts, at: place)
    }
}
