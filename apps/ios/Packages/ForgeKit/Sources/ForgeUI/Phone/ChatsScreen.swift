import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// The app's first screen: the chats, the lead's first and pinned, then the
/// projects', and under them the bots (docs/spec-ios.md §5.2).
struct ChatsScreen: View {
    let session: Session
    let store: FactoryStore

    var body: some View {
        let chats = [Leader.everyones] + store.busyProjects.map(\.name)
        Page(
            session, store, .chats,
            needs: store.busyBoards.union(Need.ofActivity).union([.bots, .projects, .asks])
                .union(chats.map { Need.newest(in: $0) }),
            problems: [store.projects.problem, store.bots.problem, store.asks.problem],
            // What a bot works on would take the place of what it's for.
            isRead: store.projects.value != nil && store.bots.value != nil && store.runs.isSettled
                && store.asks.isSettled,
            hasPrompt: true
        ) { _ in
        } content: { seen in
            factorys(seen)
            ForEach(store.busyProjects, id: \.name) { project in
                row(project, seen)
            }
            let quiet = store.quietProjects.count
            if quiet > 0 {
                let what = quiet == 1 ? "project" : "projects"
                Opening(place: .quiet, spoken: "\(quiet) quiet \(what)") {
                    ShowMore(words: "\(quiet) quiet \(what)", hasLead: false)
                        .padding(.leading, Phone.plate + Space.m)
                }
            }
            // The lead is the first row: its face over that chat opens its page.
            let bots = store.team.filter { $0.id != store.lead?.id }
            if !bots.isEmpty {
                SectionLabel(name: "Bots")
                ForEach(bots, id: \.id) { bot in
                    row(bot, seen)
                }
            }
        }
    }

    /// The factory's chat, as its lead: that's who answers there.
    private func factorys(_ seen: Seen) -> some View {
        let lead = store.lead
        let name = lead.map { inALine($0.id) } ?? "Chat"
        let said = seen.said(in: Leader.everyones)
        let line = said.line ?? SecondLine(.words("Ask for a project, or anything else"))
        let isNew = store.hasNewsInFactorysChat
        return ChatsRow(
            place: .factorysChat, looks: lead.map { [seen.looks[$0.id]] } ?? [], name: name,
            works: lead.map(store.works) ?? false, time: said.time, isPinned: true, isNew: isNew,
            spoken: [name, "pinned", line.spoken, said.time, isNew ? "new messages" : nil]
                .compactMap(\.self).joined(separator: ", ")
        ) {
            SecondLineView(line: line)
        }
    }

    private func row(_ project: ProjectInfo, _ seen: Seen) -> some View {
        let name = inALine(project.name)
        let said = seen.said(in: project.name)
        let line = project.waits
            ? SecondLine(.status(.asksYou), project.left.map(SecondLine.Part.words))
            : said.line ?? seen.second(of: project)
        let isNew = store.hasNews(in: project.name)
        let time = said.time ?? seen.moment.brief(project.lastAtMs)
        return ChatsRow(
            place: .chat(project.name), looks: project.bots.prefix(4).map { seen.looks[$0] },
            symbol: .project, name: name, time: time, isNew: isNew,
            spoken: [name, line?.spoken, time, isNew ? "new messages" : nil]
                .compactMap(\.self).joined(separator: ", ")
        ) {
            if let line { SecondLineView(line: line) }
        }
    }

    private func row(_ bot: BotInfo, _ seen: Seen) -> some View {
        let name = inALine(bot.id)
        let line = seen.second(of: bot)
        return ChatsRow(
            place: .bot(bot.id), looks: [seen.looks[bot.id]], name: name,
            works: line.saysWorking, spoken: "\(name), \(line.spoken)"
        ) {
            SecondLineView(line: line)
        }
    }
}

extension Seen {
    /// How the newest thing said in a chat begins, and when it was said.
    func said(in channel: String) -> (line: SecondLine?, time: String?) {
        let messages = store[newest: channel].value ?? []
        let line = newest(of: messages).map { SecondLine(.words($0)) }
        return (line, line == nil ? nil : messages.last.map { moment.brief($0.tsMs) })
    }
}
