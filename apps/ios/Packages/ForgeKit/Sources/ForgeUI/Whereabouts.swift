import ForgeStore
import SwiftUI

enum Tabs: CaseIterable {
    /// Everything that waits for you.
    case waiting
    case projects
    /// The bots, and the factory's chat over them.
    case bots
}

/// Where the person is: the tab in front, what's open on each, and what
/// they wrote and didn't send. Each tab keeps its own place.
@MainActor @Observable
final class Whereabouts {
    /// The app opens where what waits for you stands.
    private(set) var tab = Tabs.waiting
    var open: [Tabs: [Place]] = [:]
    /// Grows each time a tab's first screen is asked to go to its top.
    private(set) var toTop: [Tabs: Int] = [:]

    /// The factory shown, once there's one.
    private var factory: String?
    /// By factory. Only in memory: it's the person's words.
    private var drafts: [String?: String] = [:]

    /// What's in the prompt of a screen that's no chat and no card: one text
    /// that follows you between those screens. Each factory has its own, as
    /// the bots it names are that factory's.
    var draft: String {
        get { drafts[factory] ?? "" }
        set { drafts[factory] = newValue }
    }

    /// Question navigation lasts for this window, not for a chat view's life.
    @ObservationIgnored private var questionQueues: [String: Questions] = [:]

    func questions(in store: FactoryStore) -> Questions {
        if let queue = questionQueues[store.id] { return queue }
        let queue = Questions()
        questionQueues[store.id] = queue
        return queue
    }

    /// A legacy Waiting link still names the exact question to open.
    var ask: Int?
    /// Or the run shown there, if you chose one.
    var leftRun: Int?

    /// The card shown beside its board, in the Mac app.
    var beside: Int?

    /// The ask you're answering in words. The dock is out of the way then.
    var answers: Int?

    /// The chat that opens with the cursor in its prompt.
    private(set) var writesOn: Talk?

    /// Opens a chat to write in it at once.
    func write(on talk: Talk) {
        writesOn = talk
        open(talk)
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
        open[tab, default: []].append(place)
    }

    /// Another tab comes to the front as it was left. The one in front goes
    /// to its first screen, and from there to its top.
    func tap(_ tapped: Tabs) {
        if tapped != tab {
            tab = tapped
        } else if !open[tab, default: []].isEmpty {
            open[tab] = []
        } else {
            toTop[tab, default: 0] += 1
        }
    }

    /// Another factory is shown: each tab is at its first screen.
    func show(_ shown: String?) {
        (open, beside) = ([:], nil)
        // What was written before the first one came goes on in it.
        if factory == nil, let before = drafts.removeValue(forKey: nil) {
            drafts[shown] = before
        }
        factory = shown
    }
}

/// A screen a row opens.
enum Place: Hashable {
    /// A project's page, by its name.
    case project(String)
    /// And its chat.
    case chat(String)
    case factorysChat
    case quiet
    case card(Int)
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
