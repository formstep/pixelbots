#if os(macOS)
import AppKit
import ForgeDemo
import ForgeText
import Foundation
import SwiftUI
import Synchronization
import Testing

@testable import ForgeLink
@testable import ForgeStore
@testable import ForgeUI
@testable import ForgeWire

/// The Mac app's pages while they have nothing, can't be read, or while
/// Forge isn't reached: each says it once, and the same way as the others.
@MainActor
@Suite(.serialized, .timeLimit(.minutes(5))) struct DeskStates {
    /// The made-up factory of this Mac with some answers changed or refused.
    private final class Changed: DeskLink {
        typealias Method = ForgeWire.Method

        let states: AsyncStream<LinkState>
        let notes: AsyncStream<Note>
        private let state: AsyncStream<LinkState>.Continuation
        private let demo = DemoLink()
        private let switches = Mutex<[DeskMethod]>([])
        var changes: [DeskMethod] { switches.withLock { $0 } }
        private let answers: Mutex<[String: String]>
        /// What `approval.resolve` was called for, in order.
        private let resolved = Mutex<[String]>([])
        /// What the made-up factory has by another name, letter for letter.
        private let renamed: [String: String]
        private let refused: Mutex<Set<String>>

        init(answers: [String: String] = [:], refused: Set<String> = [], renamed: [String: String] = [:]) {
            (states, state) = AsyncStream.makeStream()
            notes = AsyncStream { _ in }
            self.renamed = renamed
            self.answers = Mutex(answers)
            self.refused = Mutex(refused)
        }

        func connect() { state.yield(.open(Hello(mac: "studio-mac"))) }
        func close() { state.yield(.closed(.left)) }
        func lose() { state.yield(.closed(.macAway)) }
        func answersAgain() { refused.withLock { $0 = [] } }
        var yeses: [String] { resolved.withLock { $0 } }

        func call(_ method: Method, _ params: Data) async throws -> Data {
            if method == .approvalResolve {
                let given = try Wire.decode(DeskAnswerParams.self, from: params)
                resolved.withLock { $0.append("\(given.id) \(given.answer)") }
                answers.withLock { $0["approval.list"] = "[]" }
            }
            if let data = try changed(method.rawValue) { return data }
            return named(try await demo.call(method, named(params, back: true)))
        }

        func call(_ method: DeskMethod, _ params: Data) async throws -> Data {
            if [.routineOff, .routineOn, .routinesPause, .routinesResume].contains(method) {
                switches.withLock { $0.append(method) }
            }
            if let data = try changed(method.rawValue) { return data }
            return named(try await demo.call(method, named(params, back: true)))
        }

        private func named(_ data: Data, back: Bool = false) -> Data {
            guard !renamed.isEmpty, var text = String(data: data, encoding: .utf8) else { return data }
            for (name, other) in renamed {
                text = back ? text.replacing(other, with: name) : text.replacing(name, with: other)
            }
            return Data(text.utf8)
        }

        private func changed(_ name: String) throws -> Data? {
            if refused.withLock({ $0.contains(name) }) {
                throw LinkError.refused(RpcError(code: RpcError.invalidFactory, message: "the disk is full"))
            }
            return answers.withLock { $0[name] }.map { Data($0.utf8) }
        }
    }

    private nonisolated static let window = Setting(
        name: "desk", screen: CGSize(width: 1_180, height: 780), foot: 0, head: 0)
    private nonisolated static let places = [
        "chat", "waiting", "done:shop", "bots", "used", "knowledge", "routines", "settings", "project:shop", "files:shop",
        "bot:backend-developer", "memory:backend-developer", "about:backend-developer",
    ]

    private func stage(_ place: String, _ link: any DeskLink, _ setting: Setting = window) async throws
        -> (Stage, Session)
    {
        let session = Session(link: link, clock: .demo(), grace: .zero)
        let stage = try await Stage(DeskView(session: session, opening: place), of: session, setting)
        try await until { session.shown?.bots.value != nil && session.shown?.asks.isSettled == true }
        try await Task.sleep(for: .milliseconds(700))
        try await stage.settle()
        return (stage, session)
    }

    private func keep(_ stage: Stage, _ state: String, _ place: String) throws {
        try stage.picture().keep("e-\(state)-\(place.replacing(":", with: "-"))")
    }

    @Test(arguments: places) func thatForgeIsntReachedIsSaidOnce(_ place: String) async throws {
        let link = Changed()
        let (stage, session) = try await stage(place, link)
        link.lose()
        try await until { session.reach != nil }
        try await stage.settle()
        try keep(stage, "away", place)
        let says = try await stage.heard().filter { $0.label.contains("Pixelbots isn't") || $0.label.contains("isn't connected") }
        #expect(says.count == 1, "\(says.map(\.label))")
    }

    @Test func disconnectingDogfoodOnlySuggestsItsOwnStarter() async throws {
        let link = Changed()
        let session = Session(link: link, clock: .demo(), grace: .zero)
        let stage = try await Stage(
            DeskView(session: session, opening: "chat")
                .environment(\.isDogfoodWindow, true)
                .environment(\.startForge) { "must never start" }, of: session, Self.window)
        try await until { session.shown?.bots.value != nil }
        link.lose()
        try await until { session.reach != nil }
        try await stage.settle()
        let labels = try await stage.heard().map(\.label)
        #expect(labels.count { $0.contains("pixelbots dogfood daemon start") } == 1)
        #expect(!labels.contains { $0 == "Start Pixelbots" || $0.contains("Run forge") })
    }

    /// Where the app has a Forge to start, a button starts it, and nobody is
    /// sent to a terminal.
    @Test func aForgeThatStoppedIsStartedFromThePage() async throws {
        let link = Changed()
        let session = Session(link: link, clock: .demo(), grace: .zero)
        let stage = try await Stage(
            DeskView(session: session, opening: "chat").environment(\.startForge) { nil }, of: session, Self.window)
        try await until { session.shown?.bots.value != nil }
        #expect(try await !stage.heard().contains { $0.label == "Start Pixelbots" })
        link.lose()
        try await until { session.reach != nil }
        try await stage.settle()
        try keep(stage, "stopped", "chat")
        #expect(try await !stage.heard().contains { $0.label.contains("terminal") })
        try #require(try await stage.heard().first { $0.label == "Start Pixelbots" }).press()
        try await until { session.reach == nil }
    }

    /// What a page is made of, by its place.
    private nonisolated static let reads = [
        "waiting": "approval.list", "knowledge": "artifact.list", "files:shop": "file.list",
        "memory:backend-developer": "memory.list", "about:backend-developer": "bot.about", "project:shop": "board.show", "settings": "settings.get",
        "routines": "routine.list", "bots": "run.list", "done:shop": "result.list",
    ]

    @Test(arguments: reads.keys.sorted()) func whatCantBeReadSaysWhyAndIsTriedAgain(_ place: String) async throws {
        let link = Changed(refused: [try #require(Self.reads[place])])
        let (stage, _) = try await stage(place, link)
        try keep(stage, "failed", place)
        #expect(try await stage.heard().contains { $0.label.contains("disk is full") })
        let again = try #require(try await stage.heard().first { $0.label == "Try again" })
        link.answersAgain()
        again.press()
        try await Task.sleep(for: .milliseconds(300))
        try await stage.settle()
        #expect(try await !stage.heard().contains { $0.label.contains("disk is full") })
    }

    private nonisolated static let empties = [
        "routines": ("routine.list", #"{"here":true,"routines":[]}"#, "tell the lead what to repeat"),
        "waiting": ("approval.list", "[]", "Shall I make it"),
        "knowledge": ("artifact.list", "[]", "Ask the lead in Chat to record a decision or define a term."),
        "files:shop": ("file.list", "[]", "Ask a pixelbot to save a file from this project."),
        "memory:backend-developer": ("memory.list", #"{"memories": [], "gone": [], "count": 0, "max": 200}"#, "mention @backend-developer"),
        "about:backend-developer": ("bot.about", #"{"told": "", "skills": [], "rules": [], "policies": []}"#, "No custom instructions"),
        "done:shop": ("result.list", #"{"results": [], "total": 0}"#, "Accepted results appear here when a pixelbot finishes a card."),
        "bot:backend-developer": ("run.list", "[]", "Send a message below to start a task."),
        "bots": ("run.list", "[]", "Describe a task in Chat to get started."),
        "bot:removed": ("run.list", "[]", "Choose another pixelbot in the sidebar."),
    ]

    @Test(arguments: empties.keys.sorted()) func anEmptyPageSaysWhatWillStandThere(_ place: String) async throws {
        let (method, answer, words) = try #require(Self.empties[place])
        var answers = place == "bots" || place.hasPrefix("bot:") ? [method: answer, "approval.list": "[]"] : [method: answer]
        if place == "files:shop" { answers["artifact.list"] = "[]" }
        let (stage, _) = try await stage(place, Changed(answers: answers))
        try keep(stage, "empty", place)
        #expect(try await stage.heard().contains { $0.label.contains(words) })
    }

    @Test func projectDocumentsAreFilesAndNotFactoryKnowledge() async throws {
        let (files, _) = try await stage("files:shop", Changed(answers: ["file.list": "[]"]))
        var heard = try await files.heard()
        #expect(heard.contains { $0.role == "AXButton" && $0.label.contains("Product") })
        #expect(heard.contains { $0.role == "AXButton" && $0.label.contains("Gift cards") })
        #expect(!heard.contains { $0.label == "Glossary" })
        let product = try #require(heard.first { $0.role == "AXButton" && $0.label.contains("Product") })
        product.press()
        // The document is read only once it's chosen, which may take a moment.
        for _ in 0..<40 {
            heard = try await files.heard()
            if heard.contains(where: { $0.label.contains("Small shops sell with it") }) { break }
            try await Task.sleep(for: .milliseconds(50))
        }
        #expect(heard.contains { $0.label.contains("Small shops sell with it") })
        #expect(!heard.contains { $0.label.contains("Version ") })

        let (knowledge, _) = try await stage("knowledge", Changed())
        let factory = try await knowledge.heard()
        #expect(factory.contains { $0.label == "Glossary" })
        #expect(!factory.contains { $0.role == "AXButton" && $0.label.contains("Product") })
        #expect(!factory.contains { $0.role == "AXButton" && $0.label.contains("Gift cards") })

        let (project, _) = try await stage("project:shop", Changed())
        // Files follows Now, Done and Next, below this window's first screen.
        try await project.scroll(widerThan: Desk.sidebar.most)
        let all = try #require(try await project.heard().first { $0.role == "AXButton" && $0.label == "Files, all 7" })
        all.press()
        try await project.settle()
        #expect(try await project.heard().contains { $0.role == "AXButton" && $0.label.contains("Product") })
    }

    /// Nobody asks for a run that Forge stopped under, so it would wait unseen.
    @Test(arguments: [ColorScheme.dark, .light])
    func aRunThatWasCutOffWaitsForYou(_ scheme: ColorScheme) async throws {
        let runs = """
            [{"number": 7, "id": "r7", "bot": "tester", "channel": "#85", "status": "interrupted",
              "standing": "interrupted", "created_at_ms": 1798108260000, "updated_at_ms": 1798108300000,
              "card": 85, "card_title": "Check the file in Excel"},
             {"number": 8, "id": "r8", "bot": "backend-developer", "channel": "#83", "status": "waiting",
              "standing": "can_go_on", "created_at_ms": 1798108260000, "updated_at_ms": 1798108400000,
              "card": 83, "card_title": "Semicolons, not commas"}]
            """
        let link = Changed(answers: ["run.list": runs, "approval.list": "[]"])
        let (stage, session) = try await stage("waiting", link, Self.window.with { $0.scheme = scheme })
        #expect(session.shown?.waiting == 2)
        try keep(stage, "left-\(scheme)", "waiting")
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label.contains("tester was interrupted") })
        for button in ["Go on", "Give it up…", "Open work"] {
            #expect(heard.contains { $0.role == "AXButton" && $0.label == button }, "\(button)")
        }
        try #require(heard.first { $0.role == "AXButton" && $0.label == "Next question" }).press()
        try await stage.settle()
        #expect(try await stage.heard().contains { $0.label.contains("The limit has reset") })
    }

    /// A factory as it's made: its lead, one project, and nothing said.
    private nonisolated static let new = [
        "bot.list": """
        [{"id": "lead", "name": "lead", "description": "Plans the work", "status": "idle", "notes": 0,
          "face": {"shape": 9, "hue": 0}, "proposes_projects": true, "proposes_bots": true}]
        """,
        "project.list": """
        [{"name": "shop", "about": "", "bots": [], "answers": "lead", "open": 0, "waits": false,
          "last_at_ms": 1798108920000, "quiet": false, "folder": "shop", "path": "/Users/you/code/shop",
          "main": true}]
        """,
        "run.list": "[]", "board.list": "[]", "approval.list": "[]", "channel.history": "[]",
    ]
    /// It has a folder with code.
    private nonisolated static let asks = new.merging([
        "approval.list": "[\(readsCode("pending"))]", "approval.resolve": readsCode("approved"),
        "channel.history": """
        [{"seq": 1, "id": "m", "channel": "all", "ts_ms": 1798108920000, "author": "forge", "author_kind": "forge",
          "text": "May lead read your code in ~/code/shop?",
          "approval": {"asks": {"id": 1, "what": "May lead read your code in ~/code/shop?"}}}]
        """,
    ]) { $1 }

    private nonisolated static func readsCode(_ status: String) -> String {
        """
        {"id": 1, "status": "\(status)", "run": null, "requested_by": "forge", "channel": "all", "answer": null,
         "created_at_ms": 1798108920000, "ask": {"kind": "read_code", "bot": "lead", "folder": "~/code/shop"}}
        """
    }

    private static let begins = "Say what you want, and it proposes the work and the bots for it."

    /// The first screen of a new factory: who the lead is, and one question.
    @Test func aNewFactoryAsksInItsChatWhetherTheLeadMayReadYourCode() async throws {
        let link = Changed(answers: Self.asks)
        let (stage, session) = try await stage("chat", link)
        try keep(stage, "new", "chat")
        let heard = try await stage.heard()
        #expect(heard.count { $0.label.contains("May lead read your code") } == 1)
        for words in [Self.begins, "~/code/shop", "It changes nothing by it.", "later projects too"] {
            #expect(heard.contains { $0.label.contains(words) }, "\(words)")
        }
        #expect(heard.contains { $0.label == "Not now" })
        try #require(heard.first { $0.label == "Yes" }).press()
        try await until { session.shown?.waitingAsks.isEmpty == true }
        #expect(link.yeses == ["1 once"])
    }

    /// Your answer takes the ask's place, and the lead begins under it.
    @Test(arguments: [
        ("once", "You said yes: lead may read your code.", "This is a small shop in Rust. What do you want help with first?"),
        ("deny", "You said not now: lead asks before it reads any code.", "I haven't read your code. What does it do?"),
    ])
    func yourAnswerIsSaidOnceAndTheLeadBegins(_ answer: String, _ said: String, _ begins: String) async throws {
        let ended = #""ended": {"kind": "read_code", "command": false, "how": {"answered": {"answer": "\#(answer)", "edited": false}}}"#
        let history = """
            [{"seq": 1, "id": "m", "channel": "all", "ts_ms": 1798108920000, "author": "forge", "author_kind": "forge",
              "text": "May lead read your code in ~/code/shop?", \(ended),
              "approval": {"asks": {"id": 1, "what": "May lead read your code in ~/code/shop?"}}},
             {"seq": 2, "id": "n", "channel": "all", "ts_ms": 1798108930000, "author": "forge", "author_kind": "forge",
              "text": "\(said)", \(ended), "approval": {"answers": {"id": 1}}},
             {"seq": 3, "id": "o", "channel": "all", "ts_ms": 1798108990000, "author": "lead", "author_kind": "bot",
              "text": "\(begins)"}]
            """
        let (stage, _) = try await stage("chat", Changed(answers: Self.new.merging(["channel.history": history]) { $1 }))
        try keep(stage, "answered-\(answer)", "chat")
        let heard = try await stage.heard()
        #expect(heard.count { $0.label.contains(said) } == 1)
        #expect(heard.count { $0.label == "Change decision" } == 1)
        #expect(heard.contains { $0.label.contains(begins) })
        #expect(!heard.contains { $0.label == "Yes" || $0.label == "Not now" || $0.label.contains(Self.begins) })
    }

    /// Without code there's nothing to ask, and the prompt is the next step.
    @Test func aNewFactoryWithoutCodeSaysWhatToDo() async throws {
        let (stage, _) = try await stage("chat", Changed(answers: Self.new))
        try keep(stage, "bare", "chat")
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label.contains(Self.begins) })
        #expect(!heard.contains { $0.label.contains("read your code") })
    }

    /// A coarse screen shows each line too, not every other one.
    @Test(arguments: [1, 2]) func aLineStandsBetweenTwoRowsOnAnyScreen(_ scale: Int) throws {
        let rows = Ruled { ForEach(0..<6) { _ in Color.clear.frame(height: 41) } }
            .frame(width: 40).background(Paint.canvas).environment(\.colorScheme, .dark).environment(\.isDesk, true)
        let renderer = ImageRenderer(content: rows)
        renderer.scale = CGFloat(scale)
        let drawn = NSBitmapImageRep(cgImage: try #require(renderer.cgImage))
        let light = (0..<drawn.pixelsHigh).map { drawn.colorAt(x: 20 * scale, y: $0)?.brightnessComponent ?? 0 }
        let background = try #require(light.first)
        let lines = light.filter { $0 > background }
        #expect(lines.count == 5 && Set(lines).count == 1, "\(lines)")
    }

    @Test func aSwitchSaysWhatItsOfAndWhetherItsOn() async throws {
        let (settings, _) = try await stage("settings", Changed())
        let shared = try await settings.heard()
        #expect(shared.contains { $0.label == "Go on after a usage limit" && $0.role == "AXCheckBox" })
        #expect(!shared.contains { $0.label == "Nightly e2e" })
        let (stage, session) = try await stage("routines", Changed())
        let its = { (name: String) in
            try await stage.heard().first { $0.label == name && $0.role == "AXCheckBox" }
        }
        #expect(try await its("Nightly e2e")?.value == "1")
        #expect(try await its("Heal incident")?.value == "0")
        #expect(try await its("Go on after a usage limit") == nil)
        try #require(try await its("Allow routines to run")).press()
        try await stage.settle()
        #expect(try await its("Allow routines to run")?.value == "0")
        #expect(session.shown?.routines.value?.pausedAtMs != nil)
        #expect(try await its("Nightly e2e")?.isOn == false)
        try #require(try await its("Allow routines to run")).press()
        try await stage.settle()
        #expect(session.shown?.routines.value?.pausedAtMs == nil)
        try #require(try await its("Nightly e2e")).press()
        try await stage.settle()
        #expect(session.shown?.routines.value?.routines.first { $0.name == "nightly-e2e" }?.switch == .known(.off))
    }

    @Test func aFailedRoutineChangeKeepsTheSavedSwitch() async throws {
        let (stage, _) = try await stage("routines", Changed(refused: ["routine.disable"]))
        let nightly = {
            try await stage.heard().first { $0.label == "Nightly e2e" && $0.role == "AXCheckBox" }
        }
        try #require(try await nightly()).press()
        try await stage.settle()
        #expect(try await stage.heard().contains { $0.label.contains("disk is full") })
        #expect(try await nightly()?.value == "1")
    }

    @Test(arguments: ["pause", "resume"], [true, false])
    func routineShortcutChecksTheHost(_ command: String, _ host: Bool) async throws {
        let link = Changed(answers: host ? [:] : ["routine.list": #"{"here":false,"routines":[]}"#])
        let (stage, _) = try await stage("chat:/\(command)", link)
        try #require(try await stage.heard().first { $0.role == "AXButton" && $0.label == "Send" }).press()
        let page = try await stage.heard()
        #expect(page.contains { $0.role == "AXHeading" && $0.label == "Routines" })
        let method: DeskMethod = command == "pause" ? .routinesPause : .routinesResume
        #expect(link.changes == (host ? [method] : []))
    }

    @Test(arguments: [#"{"here":false,"routines":[]}"#, "unreadable"])
    func noRoutineWritesWithoutAConfirmedHost(_ list: String) async throws {
        let link = Changed(answers: ["routine.list": list])
        let store = FactoryStore(id: "acme", link: link, clock: .demo())
        #expect(await store.set("nightly-e2e", isOn: true) != nil)
        #expect(await store.set("nightly-e2e", isOn: false) != nil)
        #expect(await store.set(routinesPaused: true) != nil)
        #expect(await store.set(routinesPaused: false) != nil)
        #expect(link.changes.isEmpty)
    }

    @Test func onlyTheRoutineHostCanChangeSwitches() async throws {
        let list = """
            {"here":false,"routines":[{"name":"summary","action":{"kind":"bot","bot":"lead"},"switch":"on"}]}
            """
        let (stage, _) = try await stage("routines", Changed(answers: ["routine.list": list]))
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label.contains("This Mac doesn’t run") })
        #expect(heard.contains { $0.label.contains("Summary") })
        #expect(!heard.contains { $0.role == "AXCheckBox" })
    }

    /// A bot the sidebar marks as waiting for you says on its page with what,
    /// and a click opens that.
    @Test(arguments: [("tester", 41), ("code-reviewer", 42), ("designer", 43)])
    func aBotThatNeedsYouSaysWithWhat(bot: String, ask: Int) async throws {
        let (stage, session) = try await stage("bot:\(bot)", Changed())
        let store = try #require(session.shown)
        let info = try #require(store.asks.value?.first { $0.id == ask })
        let head = AskPage(info, store.place(of: info), store.leader, session.moment).head
        #expect(try await stage.heard().contains { $0.label == "Now" })
        #expect(try await !stage.heard().contains { $0.label.hasPrefix("Free.") })
        try keep(stage, "waits", bot)
        let title = store.place(of: info).title ?? inALine(head).replacing("`", with: "")
        let row = try await stage.heard().first { $0.role == "AXButton" && $0.label.hasPrefix(title) && $0.label.contains("needs you") }
        try #require(row, "\(head)").press()
        try await Task.sleep(for: .milliseconds(700))
        try await stage.settle()
        try keep(stage, "waits-opened", bot)
        #expect(try await stage.heard().contains { $0.label.hasPrefix("Chat, lead,") && $0.role == "AXButton" && $0.isSelected })
        #expect(try await stage.heard().contains { $0.label.contains(head.spoken) && $0.role != "AXButton" })
        #expect(try await stage.heard().contains { $0.label == "Later" })
    }

    /// Before and after are beside each other, with nothing to choose, and a
    /// click fills the window.
    @Test func resultsShowBeforeAndAfter() async throws {
        let (stage, session) = try await stage("done:shop", FinishedDeskLink())
        try await until { session.shown?.shelf[results: "shop", before: nil].value != nil }
        try await Task.sleep(for: .milliseconds(700))
        try await stage.settle()
        #expect(try await !stage.heard().contains { $0.role == "AXRadioButton" })
        try #require(try await stage.heard().first { $0.label == "Before" && $0.role == "AXButton" }).press()
        try await Task.sleep(for: .milliseconds(500))
        try await stage.settle()
        try keep(stage, "whole", "results")
        #expect(try await stage.heard().contains { $0.label == "Before" && $0.role == "AXHeading" })
    }

    private nonisolated static let long = [
        "Semicolons, not commas": "Write semicolons and not commas between the columns of every export that Excel opens",
        "mobile till": "the till that runs on a phone at the market on Saturdays",
        "backend-developer": "the-one-who-writes-all-of-the-code",
        "Nightly e2e": "Every night from one end to the other",
    ]

    /// Names nobody has thought of stay in their rows in the smallest window.
    @Test(arguments: ["bot:the-one-who-writes-all-of-the-code", "board:shop", "activity", "settings", "card:83"])
    func longNamesStayInTheirRows(_ place: String) async throws {
        let (stage, _) = try await stage(
            place, Changed(renamed: Self.long), Self.window.with { $0.screen.width = Desk.leastWindow.width })
        try keep(stage, "long", place.split(separator: ":").first.map(String.init) ?? place)
        // A board scrolls sideways.
        for one in try await stage.heard() where one.role == "AXButton" && place != "board:shop" {
            #expect(
                one.frame.minX >= 0 && one.frame.maxX <= Desk.leastWindow.width, "\(one.label) at \(one.frame)")
        }
    }

    /// No page needs more than the smallest window has, whatever things are
    /// called. One that did stood out of it at both ends, without its head
    /// and its prompt.
    @Test(arguments: places + ["card:83", "run:145", "waiting:48", "bot:the-one-who-writes-all-of-the-code"])
    func everyPageFitsTheSmallestWindow(_ place: String) async throws {
        let session = Session(link: Changed(renamed: Self.long), clock: .demo(), grace: .zero)
        let window = NSWindow(
            contentRect: CGRect(origin: .zero, size: Desk.leastWindow),
            styleMask: [.titled, .fullSizeContentView, .resizable], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        defer { window.close() }
        let host = NSHostingView(rootView: DeskView(session: session, opening: place))
        window.contentView = host
        try await until { session.shown?.bots.value != nil && session.shown?.asks.isSettled == true }
        // What's pushed comes half a second after its first place.
        try await Task.sleep(for: .milliseconds(1_200))
        host.layoutSubtreeIfNeeded()
        let bar = host.safeAreaInsets.top
        #expect(host.fittingSize.height <= Desk.leastWindow.height + bar, "\(host.fittingSize)")
    }

    /// The smallest window, and one as wide as a large screen.
    @Test(
        .enabled(if: ProcessInfo.processInfo.environment["FORGE_SHOTS"] != nil), arguments: places + ["waiting:48", "card:83"],
        [Desk.leastWindow, CGSize(width: 1_900, height: 1_000)])
    func aWindowOfAnySize(_ place: String, _ size: CGSize) async throws {
        let (stage, _) = try await stage(place, Changed(), Self.window.with { $0.screen = size })
        try keep(stage, "\(Int(size.width))", place)
    }
}
#endif
