import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// The bots and, under them, the channels (docs/spec-ios.md §5.2).
struct BotsScreen: View {
    let session: Session
    let store: FactoryStore

    static let needs: Set<Need> = [.bots, .channels, .runs, .asks]

    var body: some View {
        page
    }

    var page: Page<some View> {
        let problems = [
            store.bots.problem, store.channels.problem, store.runs.problem, store.asks.problem,
        ]
        return Page(session, store, needs: Self.needs, problems: problems) { seen in
            if let bots = store.bots.value {
                if bots.isEmpty {
                    EmptyLine(
                        "This factory has no bots yet. Run \(Text("forge").monospaced()) on your Mac to set them up."
                    )
                }
                ForEach(bots, id: \.id) { bot in
                    row(bot, seen, isLast: bot.id == bots.last?.id)
                }
                channels(store.channels.value ?? [], bots)
            } else if store.bots.problem == nil, session.reach == nil {
                Skeleton()
            }
        }
    }

    private func row(_ bot: BotInfo, _ seen: Seen, isLast: Bool) -> some View {
        let chat = "@\(bot.id)"
        let second = seen.second(of: bot)
        return row(inALine(bot.name), second, chat: chat, isLast: isLast) {
            AvatarView(avatar: Avatar(seen.sparks[bot.id], bot.status))
        }
    }

    @ViewBuilder
    private func channels(_ channels: [ChannelInfo], _ bots: [BotInfo]) -> some View {
        if !channels.isEmpty {
            SectionLabel(name: "Channels")
            ForEach(channels, id: \.name) { channel in
                let who = SecondLine(.words(channel.who(among: bots)))
                let isLast = channel.name == channels.last?.name
                row(inALine(channel.name), who, chat: channel.name, isLast: isLast) {
                    LeadSymbol(symbol: .channel)
                }
            }
        }
    }

    private func row(
        _ name: String, _ second: SecondLine, chat: String, isLast: Bool,
        @ViewBuilder lead: () -> some View
    ) -> some View {
        let isNew = store.hasNews(in: chat)
        let spoken = "\(name), \(second.spoken)" + (isNew ? ", new messages" : "")
        return Opening(place: .chat(chat), spoken: spoken) {
            Row(isLast: isLast, lead: lead) {
                NameAndLine(name: name, second: second)
            } tail: {
                if isNew { Unread() }
            }
        }
    }
}

/// A name over its second line, each on one line until the text is large.
private struct NameAndLine: View {
    let name: String
    let second: SecondLine

    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        Group {
            Text(verbatim: name)
                .font(Typeface.headline)
                .foregroundStyle(Paint.text)
            SecondLineView(line: second)
        }
        .lineLimit(size.isAccessibilitySize ? nil : 1)
    }
}

/// Something new in a chat. It isn't amber: it doesn't wait for you.
private struct Unread: View {
    private static let size: CGFloat = 9

    var body: some View {
        Circle()
            .fill(Paint.text)
            .frame(width: Self.size, height: Self.size)
    }
}
