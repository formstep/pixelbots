#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// A bot's cards by how they stand, over all its projects: what's in its
/// hands now with its last words on it, then what comes next and what it
/// finished, a line each.
struct DeskWork: View {
    let work: [BotsWork]
    let seen: Seen
    let bot: String

    var body: some View {
        let all = work.flatMap { work in work.cards.map { DeskTask(card: $0, project: work.id) } }
        let now = all.filter { !$0.card.isDone && $0.card.turnOnBotsPage < 2 }
        let next = all.filter { !$0.card.isDone && $0.card.turnOnBotsPage >= 2 }
        let done = all.filter(\.card.isDone).sorted {
            ($0.card.updatedAtMs, $0.card.number) > ($1.card.updatedAtMs, $1.card.number)
        }
        if now.isEmpty {
            EmptyLine("Free. Write below to give \(inALine(bot)) something to do.")
                .padding(.top, -Space.m)
        }
        DeskTasks(name: "Now", tasks: now, seen: seen, isFirst: true)
        DeskTasks(name: "Next", tasks: next, seen: seen)
        DeskTasks(name: "Done", tasks: done, seen: seen)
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
            HStack(alignment: .firstTextBaseline, spacing: Space.s) {
                Text(verbatim: inALine(task.card.title))
                    .type(.body)
                    .foregroundStyle(Paint.text)
                    .lineLimit(1)
                Spacer(minLength: Space.s)
                Text(verbatim: inALine(task.project)).type(.subheadline).foregroundStyle(Paint.muted)
                    .lineLimit(1)
                Text(verbatim: "·").type(.subheadline).foregroundStyle(Paint.muted)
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

    var body: some View {
        let left = of - shown
        if left > 0 || shown > first {
            Button {
                withAnimation(Motion.fade) { shown = left > 0 ? shown + Desk.cards : first }
            } label: {
                Text(verbatim: left > 0 ? "Show \(min(left, Desk.cards)) more" : "Show fewer")
                    .type(.subheadline)
                    .foregroundStyle(Paint.muted)
                    .padding(.vertical, Space.xs)
            }
            .buttonStyle(DeskRowStyle(hangs: true))
        }
    }
}
#endif
