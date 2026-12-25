import SwiftUI

/// Where the person is: the tab in front, what's open on each, and what
/// they wrote and didn't send. Each tab keeps its own place.
@MainActor @Observable
final class Whereabouts {
    private(set) var tab = Tabs.chats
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

    func push(_ place: Place) {
        open[tab, default: []].append(place)
    }

    /// The lead's chat, where what waits for you stands, over what's open.
    func openLead() {
        if open[tab]?.last != .lead { push(.lead) }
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
        open = [:]
        // What was written before the first one came goes on in it.
        if factory == nil, let before = drafts.removeValue(forKey: nil) {
            drafts[shown] = before
        }
        factory = shown
    }
}
