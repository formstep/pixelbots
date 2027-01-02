import ForgeText
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

/// The phone's three places; the older ask pages remain reachable from Chat
/// until the shared question tray arrives (#328).
@MainActor
@Suite(.serialized) struct SimplePhone {
    @Test func onlyAnExplicitChangeOfTabMovesTheSelection() throws {
        let place = Whereabouts()
        place.tap(.bots, animated: true)
        let move = try #require(place.tabMove)
        #expect(move.offset(at: move.start) == -2)
        #expect(move.offset(at: move.start.addingTimeInterval(Motion.tabTime * 2)) == 0)
        place.tap(.projects, animated: true)
        #expect(place.tabMove?.from == .bots)
        place.tap(.projects, animated: true)
        #expect(place.tabMove == nil)
        #expect(place.toTop[.projects] == 1)
        place.tap(.chats)
        #expect(place.tabMove == nil)
        place.tap(.bots, animated: true)
        place.showQuestion(nil)
        #expect(place.tabMove == nil)
    }

    @Test func threePlacesKeepTheirOwnStack() {
        #expect(Tabs.allCases.map(\.name) == ["Chat", "Projects", "Bots"])
        let whereAt = Whereabouts()
        whereAt.push(.card(83))
        for tab in Tabs.allCases.dropFirst() {
            whereAt.tap(tab)
            #expect(whereAt.open[tab, default: []].isEmpty)
            whereAt.push(.card(84))
        }
        whereAt.tap(.chats)
        #expect(whereAt.open[.chats] == [.card(83)])
        whereAt.tap(.chats)
        #expect(whereAt.open[.chats] == [])
        let top = whereAt.toTop[.chats, default: 0]
        whereAt.tap(.chats)
        #expect(whereAt.toTop[.chats] == top + 1)
    }

    @Test func openingsDoNotRestoreRemovedTabsOrConversations() {
        for removed in ["chats", "waiting", "results", "activity", "chat:shop"] {
            #expect(StartsAt(removed) == nil, "\(removed)")
        }
        #expect(StartsAt("chat")?.places == [])
        #expect(StartsAt("projects")?.tab == .projects)
        #expect(StartsAt("bots")?.tab == .bots)
        #expect(StartsAt("used")?.places == [.used])
        #expect(StartsAt("ask:41")?.tab == .chats)
        #expect(StartsAt("project:shop")?.places == [.project("shop")])
    }

    @Test func questionsOpenOverThePromptWithoutLosingADraft() async throws {
        let demo = try await Demo()
        let whereAt = Whereabouts()
        demo.store.chat(.lead).draft = "Keep these words"
        let stage = try await Stage(
            FirstScreen(session: demo.session, tab: .chats), of: demo.session, .dark, whereAt)
        let button = try #require(try await stage.heard().first { $0.label == "3 questions wait" })
        button.press()
        try await stage.settle()
        #expect(whereAt.open[.chats, default: []].isEmpty)
        #expect(whereAt.questions(in: demo.store).shown == .ask(41))
        #expect(demo.store.chat(.lead).draft == "Keep these words")
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label.hasPrefix("tester wants to run a command") })
        #expect(heard.filter { $0.label.hasSuffix("asks for Face ID") }.allSatisfy { !$0.isOn })
        try #require(heard.first { $0.label == "Later" }).press()
        try await stage.settle()
        #expect(demo.store.chat(.lead).draft == "Keep these words")
        whereAt.tap(.projects)
        whereAt.push(.project("shop"))
        whereAt.push(.ask(43))
        #expect(whereAt.tab == .chats && whereAt.open[.projects] == [.project("shop")])
        try await stage.settle()
        #expect(whereAt.questions(in: demo.store).shown == .ask(43))
    }

    @Test func talkingToABotBeginsWordsInTheSingleChatWithoutSending() async throws {
        let demo = try await Demo()
        let whereAt = Whereabouts()
        whereAt.tap(.bots)
        demo.store.chat(.lead).draft = "keep the header"
        let stage = try await Stage(
            FirstScreen(session: demo.session, tab: .bots), of: demo.session, .dark, whereAt)
        try #require(try await stage.heard().first { $0.label.hasPrefix("backend-developer,") }).press()
        try await stage.settle()
        #expect(try await stage.heard().contains { $0.role == "AXTextField" && $0.label == "Write to backend-developer" })
        #expect(whereAt.tab == .bots)
        #expect(demo.store.chat(.lead).draft == "keep the header")
    }

    @Test func aBotLinkUsesTheSameTimelineWithinItsCurrentTab() async throws {
        let demo = try await Demo()
        let at = Whereabouts()
        at.tap(.projects)
        at.push(.project("shop"))
        at.push(.bot("backend-developer"))
        let stage = try await Stage(
            PushedScreen(session: demo.session, place: .bot("backend-developer"), tab: .projects),
            of: demo.session, .dark, at, at: .bot("backend-developer"))
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label.hasPrefix("backend-developer,") && $0.isSelected })
        #expect(heard.contains { $0.label == "Today" })
        #expect(heard.contains { $0.role == "AXTextField" && $0.label == "Write to backend-developer" })
        #expect(at.open[.projects] == [.project("shop"), .bot("backend-developer")])
        try stage.picture().keep("phone-linked-bot-dark")
    }

    @Test func anUnknownBotCannotBeWrittenToOrPretendToHaveWork() async throws {
        let demo = try await Demo()
        let stage = try await Stage(PhoneBots(session: demo.session, store: demo.store, bot: "old-bot"),
            of: demo.session)
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label == "old-bot isn't there any more." })
        #expect(!heard.contains { $0.role == "AXTextField" || $0.label == "Now" || $0.label == "Today" })
    }

    @Test func notYetBeginsAMessageOnceAndSendsNothing() async throws {
        let demo = try await Demo()
        let whereAt = Whereabouts()
        demo.store.chat(.lead).draft = "keep these words"
        whereAt.tap(.projects)
        whereAt.push(.project("shop"))
        whereAt.write(about: 83, in: demo.store)
        whereAt.write(about: 83, in: demo.store)
        #expect(demo.store.chat(.lead).draft == "#83 keep these words")
        #expect(demo.store.chat(.lead).outgoing.isEmpty)
        #expect(whereAt.tab == .chats)
        #expect(whereAt.open[.projects] == [.project("shop")])
        #expect(whereAt.takesWords(for: .lead))
        #expect(!whereAt.takesWords(for: .lead))
    }

    @Test func aFailureNeverFallsBackToFinished() async throws {
        let demo = try await Demo()
        let clock = demo.session.clock
        let seen = Seen(demo.store, at: Moment(clock.now(), calendar: clock.calendar), isAway: false)
        let failure = try #require(seen.timeline(of: demo.store.runs.value ?? [])
            .flatMap(\.moments).first { $0.does == "got stuck on" })
        let row = PhoneBotMoment(store: demo.store, moment: failure, look: nil, hasFace: true)
        #expect(row.second.spoken.hasPrefix("got stuck"))
        #expect(!row.second.spoken.contains("finished"))
    }

    @Test func workThatNeedsAnAnswerIsNotAlsoFinishedInTheTimeline() async throws {
        let demo = try await Demo()
        let stage = try await Stage(FirstScreen(session: demo.session, tab: .bots), of: demo.session)
        let rows = try await stage.heard().filter { $0.role == "AXButton" && $0.label.contains("Refund a part of an order") }
        #expect(rows.count == 1)
        #expect(rows.first?.label.contains("needs you") == true)
    }

    @Test func botChoicesUseTheDrawnRoomAndLeaveOtherNamesReadable() async throws {
        let demo = try await Demo()
        let clock = demo.session.clock
        let seen = Seen(demo.store, at: Moment(clock.now(), calendar: clock.calendar), isAway: false)
        let bot = try #require(demo.store.team.first { $0.id == "backend-developer" })
        let stage = try await Stage(
            PhoneBotChoice(bot: bot, seen: seen, selected: "tester", choose: {}),
            of: demo.session, .dark)
        let button = try #require(try await stage.heard().first { $0.label.hasPrefix("backend-developer,") })
        #expect(button.frame.width >= Phone.botChoice)
        #expect(abs(button.frame.height - Phone.botChoiceHeight) < 1)
    }

    @Test func projectAndBotTabsReadTheirOwnContentOverTheLeadsPrompt() async throws {
        let demo = try await Demo()
        for tab in Tabs.allCases.dropFirst() {
            for setting in [Setting.dark, .light] {
                let whereAt = Whereabouts()
                whereAt.tap(tab)
                let stage = try await Stage(
                    FirstScreen(session: demo.session, tab: tab), of: demo.session, setting, whereAt)
                let heard = try await stage.heard()
                #expect(heard.contains { $0.role == "AXTextField" && $0.label.hasPrefix("Message lead") })
                #expect(heard.contains { $0.role == "AXTabGroup" })
                try stage.picture().keep("simple-\(tab)-\(setting.name)")
                if tab == .projects {
                    let shop = try #require(heard.first { $0.label.hasPrefix("shop,") })
                    shop.press()
                    #expect(whereAt.open[tab] == [.project("shop")])
                } else {
                    let builder = try #require(heard.first { $0.label.hasPrefix("backend-developer,") })
                    builder.press()
                    try await stage.settle()
                    #expect(try await stage.heard().contains { $0.label == "Builds what runs behind the apps" })
                    let selected = try #require(try await stage.heard().first { $0.label.hasPrefix("backend-developer,") })
                    #expect(selected.isSelected)
                    try stage.picture().keep("simple-bots-selected-\(setting.name)")
                    selected.press()
                    try await stage.settle()
                    #expect(try await !stage.heard().contains { $0.label == "Builds what runs behind the apps" })
                }
            }
        }
    }

    @Test func aPhonePromptKeepsTheDraftAndRefusesEmptyOrOversizeSends() async throws {
        let demo = try await Demo()
        for draft in [" \n ", String(repeating: "a", count: Starts.most + 1)] {
            demo.store.chat(.lead).draft = draft
            let stage = try await Stage(
                FirstScreen(session: demo.session, tab: .chats), of: demo.session)
            let send = try #require(try await stage.heard().first { $0.label == "Send" && $0.role == "AXButton" })
            #expect(!send.isOn)
            send.press()
            try await stage.settle()
            #expect(demo.store.chat(.lead).draft == draft)
            #expect(demo.store.chat(.lead).outgoing.isEmpty)
        }
    }

    @Test func theChatHasThreeTabsAndTheQuestionCount() async throws {
        let demo = try await Demo()
        for setting in [Setting.dark, .light] {
            let whereAt = Whereabouts()
            whereAt.questions(in: demo.store).later()
            let stage = try await Stage(
                FirstScreen(session: demo.session, tab: .chats), of: demo.session, setting, whereAt)
            let heard = try await stage.heard()
            let bar = try #require(heard.first { $0.role == "AXTabGroup" })
            let tabs = heard.filter { $0.role == "AXButton" && bar.frame.contains($0.frame) }
            #expect(tabs.map(\.label) == ["Chat, 3", "Projects", "Bots"])
            #expect(tabs.map(\.isSelected) == [true, false, false])
            #expect(!heard.contains { $0.label.contains("pinned") || $0.label == "Waiting, 3" })
            #expect(heard.contains { $0.label == "3 questions wait" && $0.role == "AXButton" })
            let prompt = try #require(heard.first { $0.role == "AXTextField" })
            #expect(prompt.label == "Message lead, or a bot with @")
            #expect(prompt.frame.height > 0 && prompt.frame.maxY < bar.frame.minY)
            let picture = try stage.picture()
            try picture.keep("simple-chat-\(setting.name)")
            #expect(picture.has(.text, in: bar.frame), "The selected tab is drawn, not just in VoiceOver")
            #expect(abs(picture.promptHeight(setting.scheme) - Phone.promptHeight) <= 1)
            let send = try #require(heard.first { $0.label == "Send" && $0.role == "AXButton" })
            #expect(abs(send.frame.midY - prompt.frame.midY) <= 1,
                "The discs stay beside the words, not below them")
            #expect(send.frame.minX >= prompt.frame.maxX)
        }
    }
}
