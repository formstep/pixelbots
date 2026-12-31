import AskSamples
import Foundation
import Testing

@testable import ForgeText
@testable import ForgeWire

private let moment = Moment(Date(timeIntervalSince1970: 100_000), calendar: Calendar(identifier: .gregorian))
private let command = Asks.permission(
    #"{"kind": "command", "line": "ls", "asking": ["ls"], "cwd": "/shop"}"#)

/// As forged sends it to a phone. Without `shown` not all of it is sent.
private func drawn(_ ask: String, shown: String? = "ab") throws -> AskPage {
    var info = try Asks.info(ask)
    info.shown = shown
    return AskPage(info, AskPlace(), .bot(lead), moment)
}

/// The rows of docs/spec-ios.md §6.3 for when a signed answer isn't offered.
@Suite struct AnswerWays {
    @Test(arguments: [
        (AskPage.Way.off(mac: "studio-mac"), "Allowing from a phone is off on studio-mac."),
        (.noKey, "This phone has no Face ID, so it can't answer this."),
        (.keyGone, "Face ID changed since this phone was paired. Pair it again to answer from here."),
    ])
    func whereNoSignedAnswerCanBeGivenItSaysWhy(way: AskPage.Way, why: String) throws {
        let budget = #"{"kind": "budget", "budget": "x", "reached": "r", "more": "150 more tool calls"}"#
        for ask in [command, budget] {
            let page = try drawn(ask).on(way)
            #expect(page.answers == nil && page.under(way).isEmpty)
            #expect(page.onMac == .init(head: "Answer this on your Mac", why: why))
            // It's the ask as it was, but for the answers.
            #expect(try page.box == drawn(ask).box && page.facts == drawn(ask).facts)
        }
    }

    /// Those need no signature.
    @Test(arguments: [AskPage.Way.off(mac: "studio-mac"), .noKey, .keyGone, .all])
    func aQuestionAndAMentionAreAnsweredAllTheSame(way: AskPage.Way) throws {
        for ask in [
            #"{"kind": "question", "about": "a", "question": "q", "choices": ["Red"], "tainted": false}"#,
            #"{"kind": "mention", "bot": "qa", "channel": "shop", "run": 1, "text": "x", "tainted": false}"#,
        ] {
            let whole = try drawn(ask, shown: nil)
            #expect(whole.on(way) == whole && whole.answers != nil)
            #expect(!whole.isOff(way) && whole.under(way).isEmpty)
        }
    }

    @Test func oneThatIsntSentWholeIsAnsweredOnTheMac() throws {
        let page = try drawn(command, shown: nil).on(.all)
        #expect(page.answers == nil)
        #expect(page.onMac?.why == "This text goes on. Your Mac says more about it.")
        let write = """
            {"kind": "file", "op": "write", "path": "a", "write": {"new": false, "empty": false,
             "added": 19, "removed": 4, "more": 12, "diff": []}}
            """
        let cut = try drawn(Asks.permission(write), shown: nil).on(.all)
        #expect(cut.answers == nil && cut.onMac?.head == "12 more changed lines aren't shown here.")
        #expect(cut.onMac?.why == "Your Mac shows the whole change.")
    }

    @Test func aPermissionSaysWhatOnlyTheMacDoes() throws {
        let asked = try drawn(command).on(.all)
        #expect(asked.answers == .signed("Allow once", "Deny") && asked.onMac == nil)
        #expect(
            asked.under(.all)
                == ["Keeping a rule or changing the command is done on your Mac."])
        let read = #"{"kind": "file", "op": "read", "path": "a"}"#
        #expect(
            try drawn(Asks.permission(read)).on(.all).under(.all)
                == ["Keeping a rule is done on your Mac."])
    }

    @Test func withoutTheMacItSaysToConnect() throws {
        let asked = try drawn(command).on(.all)
        #expect(asked.under(.all, isAway: true).last == "Connect to answer.")
        #expect(!asked.under(.all).contains("Connect to answer."))
        // What can't be answered here doesn't get better by it.
        let off = try drawn(command).on(.noKey)
        #expect(off.under(.noKey, isAway: true).isEmpty)
    }

    /// The names only the app would say wrongly: an ask's own aren't touched.
    @Test func anAppThatGivesNoneDrawsThemAllTheSame() throws {
        let asked = try drawn(command, shown: nil)
        #expect(asked.on(.notYet) == asked && asked.isOff(.notYet))
        #expect(asked.under(.notYet) == [AskPage.cantYet])
    }

    /// Over the relay until I9: a mention is answered, and the others are
    /// drawn and off, whatever this phone's key is.
    @Test func anAppThatGivesAMentionsGivesNoOther() throws {
        let mention = #"{"kind": "mention", "bot": "qa", "channel": "shop", "run": 1, "text": "x"}"#
        let seen = try drawn(mention, shown: nil)
        #expect(seen.on(.mentions) == seen && !seen.isOff(.mentions))
        #expect(seen.under(.mentions).isEmpty)
        #expect(seen.under(.mentions, isAway: true) == ["Connect to answer."])
        #expect(seen.isOff(.notYet) && seen.under(.notYet) == [AskPage.cantYet])
        let question = #"{"kind": "question", "about": "a", "question": "q", "choices": ["Red"]}"#
        let budget = #"{"kind": "budget", "budget": "x", "reached": "r", "more": "1 more"}"#
        for ask in [command, budget, question] {
            for shown in ["ab", nil] {
                let page = try drawn(ask, shown: shown)
                #expect(page.on(.mentions) == page && page.isOff(.mentions))
                // Connecting wouldn't help.
                for isAway in [true, false] {
                    #expect(page.under(.mentions, isAway: isAway) == [AskPage.cantYet])
                }
            }
        }
    }

    /// Each kind of docs/spec-ios.md §6.7: whatever the way, no answer.
    @Test(arguments: [AskPage.Way.notYet, .mentions, .all, .noKey])
    func whatOnlyTheMacAnswersHasNoneOnAnyWay(way: AskPage.Way) throws {
        let theirs = ["trust", "proposal", "mcp_tools", "plan", "project_change", "new_bot", "bot_change", "term"]
        for kind in theirs {
            for ask in try #require(Asks.all[kind]) {
                let page = try drawn(ask).on(way)
                #expect(page.answers == nil && page.onMac != nil, "\(kind)")
            }
        }
        #expect(try drawn(#"{"kind": "oracle"}"#).on(way).answers == nil)
        var info = try Asks.info(command)
        (info.shown, info.holdsMore) = ("ab", true)
        #expect(AskPage(info, AskPlace(), .bot(lead), moment).on(way).answers == nil)
    }
}
