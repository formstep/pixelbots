#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// Who a bot is, in the middle of its page, and what it's doing now.
struct DeskBotHead: View {
    let bot: BotInfo
    let look: Look?
    let works: Bool

    var body: some View {
        VStack(spacing: Space.m) {
            FaceView(look: look, pixel: Pixel.page, isLooking: works, isAwake: true)
            VStack(spacing: Space.xs) {
                Text(verbatim: inALine(bot.id))
                    .type(.title1)
                    .foregroundStyle(Paint.text)
                    .accessibilityAddTraits(.isHeader)
                Text(verbatim: inALine(bot.description))
                    .type(.body)
                    .foregroundStyle(Paint.muted)
                    .multilineTextAlignment(.center)
                    .textSelection(.enabled)
            }
        }
        .frame(maxWidth: .infinity)
        .padding(.top, Space.xl)
        .padding(.bottom, Space.m)
    }
}

/// A bot's cards by how they stand, over all its projects: what's in its
/// hands now, large; then what comes next and what it finished, a line each.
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
        VStack(alignment: .leading, spacing: Space.xxl) {
            if now.isEmpty {
                Text("Free. Write below to give \(inALine(bot)) something to do.")
                    .type(.body)
                    .foregroundStyle(Paint.muted)
                    .frame(maxWidth: .infinity)
            } else {
                VStack(spacing: Space.s) {
                    ForEach(now, id: \.card.number) { DeskNow(task: $0, seen: seen) }
                }
            }
            DeskTasks(name: "Next", tasks: next, seen: seen)
            DeskTasks(name: "Done", tasks: done, seen: seen)
        }
        .padding(.top, Space.l)
    }
}

struct DeskTask: Hashable {
    let card: CardInfo
    let project: String
}

/// A card in the bot's hands: how it stands, what it is, and the bot's last
/// words on it.
private struct DeskNow: View {
    let task: DeskTask
    let seen: Seen

    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        let told = seen.told(ofBots: task.card)
        Button { whereabouts.push(.card(task.card.number)) } label: {
            VStack(alignment: .leading, spacing: Space.s) {
                HStack(spacing: Space.s) {
                    if let second = told.second { SecondLineView(line: second) }
                    Spacer(minLength: Space.m)
                    Text(verbatim: inALine(task.project)).type(.footnote).foregroundStyle(Paint.muted)
                }
                Text(verbatim: inALine(task.card.title)).type(.title2).foregroundStyle(Paint.text)
                if let words = told.words {
                    Text(verbatim: words)
                        .type(.body)
                        .foregroundStyle(Paint.muted)
                        .lineLimit(3)
                }
            }
            .multilineTextAlignment(.leading)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(Space.l)
            .background(Paint.panel, in: .rect(cornerRadius: Corner.box))
            .contentShape(.rect(cornerRadius: Corner.box))
        }
        .buttonStyle(.plain)
        .lighterWhenOver()
        .accessibilityElement(children: .combine)
    }
}

/// Cards of one kind, a line each: `Tax rates for 2026    shop · waits for #83`.
private struct DeskTasks: View {
    let name: LocalizedStringKey
    let tasks: [DeskTask]
    let seen: Seen

    @State private var most = Desk.few
    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        if !tasks.isEmpty {
            VStack(alignment: .leading, spacing: 0) {
                Text(name)
                    .type(.headline)
                    .foregroundStyle(Paint.text)
                    .padding(.leading, Desk.rowIn)
                    .padding(.bottom, Space.s)
                    .accessibilityAddTraits(.isHeader)
                ForEach(tasks.prefix(most), id: \.card.number) { task in
                    Button { whereabouts.push(.card(task.card.number)) } label: { row(task) }
                        .buttonStyle(DeskRowStyle())
                        .help(Text(verbatim: "#\(task.card.number)"))
                }
                if tasks.count > most {
                    Button { most += Desk.cards } label: {
                        Text("\(tasks.count - most) more").type(.callout).foregroundStyle(Paint.muted)
                            .padding(.vertical, Space.xs)
                    }
                    .buttonStyle(DeskRowStyle())
                }
            }
        }
    }

    private func row(_ task: DeskTask) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: Space.l) {
            Text(verbatim: inALine(task.card.title))
                .type(.body)
                .foregroundStyle(Paint.text)
                .lineLimit(1)
            Spacer(minLength: 0)
            Text(verbatim: under(task)).type(.footnote).foregroundStyle(Paint.muted).lineLimit(1)
        }
        .padding(.vertical, Space.xs)
        .accessibilityElement(children: .combine)
    }

    /// When it was done, or what it waits for.
    private func under(_ task: DeskTask) -> String {
        let how =
            task.card.isDone
            ? seen.moment.when(task.card.updatedAtMs) : seen.told(ofBots: task.card).second?.spoken
        return [inALine(task.project), how].compactMap(\.self).joined(separator: " · ")
    }
}
#endif
