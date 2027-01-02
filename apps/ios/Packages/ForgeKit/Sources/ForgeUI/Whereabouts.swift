import ForgeStore
import ForgeText
import SwiftUI

/// The phone's places, in the order its own tabs draw them.
enum Tabs: CaseIterable {
    /// The single conversation with the lead.
    case chats
    case projects
    case bots

    static let allCases: [Tabs] = [.chats, .projects, .bots]

}

/// Where the person is: the tab in front, what's open on each, and what
/// they wrote and didn't send. Each tab keeps its own place.
@MainActor @Observable
final class Whereabouts {
    /// The phone opens in its conversation with the lead.
    private(set) var tab = Tabs.chats {
        didSet {
            if tabMove?.to != tab { tabMove = nil }
        }
    }
    // Each navigation stack has its own dock. Share the start of a tap
    // so the incoming dock can finish the same movement.
    private(set) var tabMove: TabMove?
    var open: [Tabs: [Place]] = [:]
    /// Grows each time a tab's first screen is asked to go to its top.
    private(set) var toTop: [Tabs: Int] = [:]

    /// The factory shown, once there's one.
    private var factory: String?
    /// By factory. Only in memory: it's the person's words.
    private var drafts: [String?: String] = [:]
    /// What's written on a phone's page about one thing stays with that
    /// thing: "skip this" must never go along to another card.
    private var draftsAbout: [About: String] = [:]

    private struct About: Hashable {
        let factory: FactoryStore.ID
        let target: Writer.Target
    }

    /// The factory is the one it was written in: words that come back after
    /// you went to another one must not wait there.
    subscript(draftFor target: Writer.Target, in factory: FactoryStore.ID) -> String {
        get { draftsAbout[About(factory: factory, target: target)] ?? "" }
        set { draftsAbout[About(factory: factory, target: target)] = newValue.isEmpty ? nil : newValue }
    }

    /// What's in the prompt of a screen that's no chat and no card: one text
    /// that follows you between those screens. Each factory has its own, as
    /// the bots it names are that factory's.
    var draft: String {
        get { self[draftIn: factory] }
        set { self[draftIn: factory] = newValue }
    }

    subscript(draftIn factory: String?) -> String {
        get { drafts[factory] ?? "" }
        set { drafts[factory] = newValue }
    }

    /// The latest send belongs to this window and factory, never to one page.
    private var sentLines: [String: AfterSending] = [:]
    private var sending: [String: UUID] = [:]

    func afterSending(in store: FactoryStore) -> AfterSending? {
        sentLines[store.id].flatMap { $0.isGone ? nil : $0 }
    }

    /// Clear at send time, not when the network eventually answers. An older
    /// delivery must never replace the line for a newer message.
    func beginsSending(in store: FactoryStore) -> UUID {
        let ticket = UUID()
        sending[store.id] = ticket
        sentLines[store.id] = nil
        return ticket
    }

    func sent(_ sent: Sent, in store: FactoryStore, ticket: UUID) {
        guard sending[store.id] == ticket, case .posted(let result) = sent else { return }
        sentLines[store.id] = AfterSending(
            message: result.message, runs: result.runs, talk: Talk(place: result.message.channel, store.leader),
            isBusy: result.runs.contains { store.isBusy($0.bot, but: $0.id) })
    }

    struct MessageOpening: Equatable {
        let talk: Talk
        let id: String
    }
    var messageOpening: MessageOpening?

    func open(_ talk: Talk, at message: String) {
        messageOpening = MessageOpening(talk: talk, id: message)
        push(.conversation(talk))
    }

    /// Question navigation lasts for this window, not for a chat view's life.
    @ObservationIgnored private var questionQueues: [String: Questions] = [:]

    func questions(in store: FactoryStore) -> Questions {
        if let queue = questionQueues[store.id] { return queue }
        let queue = Questions()
        questionQueues[store.id] = queue
        return queue
    }

    #if os(macOS)
        /// An explicitly loaded local file carried into the one Chat prompt.
        var deskFile: FileContext?
    #endif

    /// A legacy Waiting link still names the exact question to open.
    var ask: Int?
    /// Or the run shown there, if you chose one.
    var leftRun: Int?

    /// The ask you're answering in words. The dock is out of the way then.
    var answers: Int?

    /// The chat that opens with the cursor in its prompt.
    private(set) var writesOn: Talk?

    /// Opens a chat to write in it at once.
    func write(on talk: Talk) {
        writesOn = talk
        open(talk)
    }

    /// "Not yet" on a phone begins a message about the card in the one chat.
    /// Words that wait there stay, and another tap doesn't name it twice.
    func write(about card: Int, in store: FactoryStore) {
        write("#\(card)", in: store)
    }

    /// Opens the one chat with the beginning of a message.
    func write(_ beginning: String, in store: FactoryStore) {
        let chat = store.chat(.lead)
        if !chat.draft.hasPrefix(beginning + " "), !chat.draft.hasPrefix(beginning + "\n") {
            chat.draft = leading(beginning, chat.draft)
        }
        tab = .chats
        open[.chats] = []
        writesOn = .lead
    }

    /// The same for a chat that's shown already, or is about to be.
    func writeHere(on talk: Talk) { writesOn = talk }

    /// Whether you opened it to write, which it's told once.
    func takesWords(for talk: Talk) -> Bool {
        guard writesOn == talk else { return false }
        writesOn = nil
        return true
    }

    func push(_ place: Place) {
        // Notifications and old links still name an ask. There is only one
        // place to answer it now; never push a second answering screen.
        switch place {
        case .ask(let id): showQuestion(id)
        case .questions: showQuestion(nil)
        default: open[tab, default: []].append(place)
        }
    }

    func showQuestion(_ id: Int?) {
        ask = id
        tab = .chats
        open[.chats] = []
        wantsQuestions = true
    }

    var wantsQuestions = false

    /// Another tab comes to the front as it was left. The one in front goes
    /// to its first screen, and from there to its top.
    func tap(_ tapped: Tabs, animated: Bool = false) {
        tabMove = animated && tapped != tab ? TabMove(from: tab, to: tapped) : nil
        if tapped != tab {
            tab = tapped
        } else if !open[tab, default: []].isEmpty {
            open[tab] = []
        } else {
            toTop[tab, default: 0] += 1
        }
    }

    func finish(_ move: TabMove) {
        if tabMove == move { tabMove = nil }
    }

    /// Where a script asked to begin.
    func start(at opening: StartsAt) {
        tab = opening.tab
        open[tab] = opening.places
    }

    /// Another factory is shown: each tab is at its first screen.
    func show(_ shown: String?) {
        open = [:]
        messageOpening = nil
        #if os(macOS)
            deskFile = nil
        #endif
        // What was written before the first one came goes on in it.
        if factory == nil, let before = drafts.removeValue(forKey: nil) {
            drafts[shown] = before
        }
        factory = shown
    }
}

/// A screen a row opens.
enum Place: Hashable {
    /// A project's cards, by its name.
    case project(String)
    case next(String)
    /// All finished work reached from one project's Done section.
    case projectResults(String)
    #if os(macOS)
    case file(project: String, name: String)
    case document(project: String, id: Int)
    case botDetail(String, DeskBotDetail)
    #endif
    /// And its chat.
    case chat(String)
    case factorysChat
    /// A receipt opens the actual conversation, not its project's work page.
    case conversation(Talk)
    case quiet
    case card(Int)
    /// The original work even when its accepted result has a different title.
    case originalCard(Int)
    /// What waits for you, whole and with its answers, by its number.
    case ask(Int)
    /// Temporary access to the existing ask pages until #328's tray arrives.
    case questions
    /// By its id.
    case bot(String)
    /// And its old chat.
    case old(String)
    /// One message whole, by its id, that's too long for its chat.
    case message(Talk, String)
    /// And what a card asks for.
    case asked(card: Int)
    case activity
    case used
    case run(Int)
    case routine(String)
    case routines
    case runs
}

/// Where the app begins when a script says so with `-open <place>`: a tab, and
/// what's open on it. It's for pictures of the made-up factory.
struct StartsAt: Equatable {
    var tab = Tabs.chats
    var places: [Place] = []
    var isSettings = false

    init?(_ written: String) {
        let parts = written.split(separator: ":", maxSplits: 1).map(String.init)
        switch (parts.first, parts.dropFirst().first) {
        case ("chat", nil): break
        case ("projects", nil): tab = .projects
        case ("bots", nil): tab = .bots
        case ("used", nil): places = [.used]
        case ("routines", nil): places = [.routines]
        case ("quiet", nil): places = [.quiet]
        case ("project", let name?): (tab, places) = (.projects, [.project(name)])
        case ("card", let number?):
            guard let number = Int(number) else { return nil }
            places = [.card(number)]
        case ("ask", let number?):
            guard let number = Int(number) else { return nil }
            places = [.ask(number)]
        case ("bot", let bot?): places = [.bot(bot)]
        case ("settings", nil): isSettings = true
        default: return nil
        }
    }
}
