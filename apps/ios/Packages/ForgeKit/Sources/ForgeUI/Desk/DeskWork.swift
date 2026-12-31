#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// What a bot waits for you with, and its cards by how they stand, over all
/// its projects: what's in its hands now with its last words on it, then what
/// comes next and what it finished, a line each.
struct DeskWork: View {
    let store: FactoryStore
    let work: [BotsWork]
    let seen: Seen
    let bot: String
    /// Whether it's at work, on a card or in a chat.
    let isBusy: Bool

    var body: some View {
        let all = work.flatMap { work in work.cards.map { DeskTask(card: $0, project: work.id) } }
        let now = all.filter { !$0.card.isDone && $0.card.turnOnBotsPage < 2 }
        let next = all.filter { !$0.card.isDone && $0.card.turnOnBotsPage >= 2 }
        let done = all.filter(\.card.isDone).sorted {
            ($0.card.updatedAtMs, $0.card.number) > ($1.card.updatedAtMs, $1.card.number)
        }
        let asks = store.waitingAsks
            .map { (id: $0.id, page: AskPage($0, store.place(of: $0), store.leader, seen.moment)) }
            .filter { $0.page.bot == bot }
        if !asks.isEmpty {
            VStack(alignment: .leading, spacing: 0) {
                SectionLabel(name: "Waits for you", isFirst: true)
                ForEach(asks, id: \.id) { DeskBotsAsk(store: store, ask: $0.id, page: $0.page) }
            }
        } else if now.isEmpty {
            EmptyLine(
                isBusy
                    ? "Works on what was asked in a chat."
                    : "Free. Write below to give \(inALine(bot)) something to do.")
        }
        DeskTasks(name: "Now", tasks: now, seen: seen, isFirst: asks.isEmpty)
        DeskTasks(name: "Next", tasks: next, seen: seen)
        DeskTasks(name: "Done", tasks: done, seen: seen)
    }
}

/// One thing it waits for you with. A click opens it whole, where it's
/// answered.
private struct DeskBotsAsk: View {
    let store: FactoryStore
    let ask: Int
    let page: AskPage

    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.run) private var run
    @Environment(\.measures) private var measures

    var body: some View {
        Button {
            (whereabouts.ask, whereabouts.leftRun) = (ask, nil)
            _ = run.does(Called(.waiting), store)
        } label: {
            VStack(alignment: .leading, spacing: Space.xs) {
                Text.coded(page.head, measures, in: .body)
                    .type(.body)
                    .foregroundStyle(Paint.text)
                if let place = page.place {
                    Text(verbatim: place)
                        .type(.subheadline)
                        .foregroundStyle(Paint.muted)
                }
            }
            .multilineTextAlignment(.leading)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.vertical, Space.xs)
            .accessibilityElement(children: .combine)
        }
        .buttonStyle(DeskRowStyle(hangs: true))
        .help("Answer it")
    }
}

struct DeskTask: Hashable {
    let card: CardInfo
    let project: String
}

/// Cards of one kind, a line each: `Tax rates for 2026    shop · waits for #83`.
private struct DeskTasks: View {
    let name: String
    let tasks: [DeskTask]
    let seen: Seen
    var isFirst = false

    @State private var most = Desk.few
    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        if !tasks.isEmpty {
            VStack(alignment: .leading, spacing: 0) {
                SectionLabel(name: name, isFirst: isFirst)
                ForEach(tasks.prefix(most), id: \.card.number) { task in
                    Button { whereabouts.push(.card(task.card.number)) } label: { row(task) }
                        .buttonStyle(DeskRowStyle(hangs: true))
                        .help(Text(verbatim: "#\(task.card.number)"))
                }
                DeskMore(shown: $most, of: tasks.count, first: Desk.few)
            }
        }
    }

    private func row(_ task: DeskTask) -> some View {
        let told = seen.told(ofBots: task.card)
        return VStack(alignment: .leading, spacing: Space.xs) {
            HStack(alignment: .firstTextBaseline, spacing: Space.xs) {
                Text(verbatim: inALine(task.card.title))
                    .type(.body)
                    .foregroundStyle(Paint.text)
                    .lineLimit(1)
                Spacer(minLength: Space.l)
                Text(verbatim: "\(inALine(task.project)) ·")
                    .type(.subheadline).foregroundStyle(Paint.muted).lineLimit(1)
                if task.card.isDone {
                    Text(verbatim: seen.moment.when(task.card.updatedAtMs))
                        .type(.subheadline).foregroundStyle(Paint.muted)
                } else if let second = told.second {
                    SecondLineView(line: second).lineLimit(1)
                }
            }
            if let words = told.words {
                Text(verbatim: words)
                    .type(.subheadline)
                    .foregroundStyle(Paint.muted)
                    .lineLimit(2)
                    .multilineTextAlignment(.leading)
            }
        }
        .padding(.vertical, Space.xs)
        .accessibilityElement(children: .combine)
    }
}

/// `Show 10 more`, under a list that shows its first ones, and the way back.
struct DeskMore: View {
    @Binding var shown: Int
    let of: Int
    let first: Int

    @Environment(\.accessibilityReduceMotion) private var isStill

    var body: some View {
        let left = of - shown
        if left > 0 || shown > first {
            Button {
                withAnimation(isStill ? nil : Motion.fade) { shown = left > 0 ? shown + Desk.cards : first }
            } label: {
                ShowMore(words: left > 0 ? "Show \(min(left, Desk.cards)) more" : "Show fewer", hasLead: false)
            }
            .buttonStyle(DeskRowStyle(hangs: true))
        }
    }
}
#endif
