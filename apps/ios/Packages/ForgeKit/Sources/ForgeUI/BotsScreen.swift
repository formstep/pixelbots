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
        let problems = [
            store.bots.problem, store.channels.problem, store.runs.problem, store.asks.problem,
        ]
        Page(
            session, store, .bots, needs: Self.needs, problems: problems,
            isRead: store.bots.value != nil
        ) {
            PageName(tab: .bots)
        } content: { seen in
            let bots = store.bots.value ?? []
            if bots.isEmpty {
                EmptyLine(
                    "This factory has no bots yet. Run \(Text("forge").monospaced()) on your Mac to set them up."
                )
            }
            ForEach(bots, id: \.id) { bot in
                row(bot, seen)
            }
            channels(store.channels.value ?? [], bots)
        }
    }

    private func row(_ bot: BotInfo, _ seen: Seen) -> some View {
        let (chat, name) = ("@\(bot.id)", inALine(bot.name))
        let second = seen.second(of: bot)
        return Opening(place: .chat(chat), spoken: spoken(name, second.spoken, chat: chat)) {
            Row {
                LeadView(lead: seen.lead(of: bot))
            } main: {
                RowText(
                    title: Text(verbatim: name), second: second, titleLines: 1, secondLines: 1)
            } tail: {
                if store.hasNews(in: chat) { Unread() }
            }
        }
    }

    @ViewBuilder
    private func channels(_ channels: [ChannelInfo], _ bots: [BotInfo]) -> some View {
        if !channels.isEmpty {
            SectionLabel(name: "Channels")
            ForEach(channels, id: \.name) { channel in
                let name = inALine(channel.name)
                let who = channel.who(among: bots)
                Opening(place: .chat(channel.name), spoken: spoken(name, who, chat: channel.name)) {
                    Row {
                        ChannelLead()
                    } main: {
                        ChannelText(name: name, who: who)
                    } tail: {
                        if store.hasNews(in: channel.name) { Unread() }
                    }
                }
            }
        }
    }

    /// What VoiceOver reads of a row.
    func spoken(_ name: String, _ second: String, chat: String) -> String {
        "\(name), \(second)" + (store.hasNews(in: chat) ? ", new messages" : "")
    }
}

/// A channel's name, and who is in it on the same line until the text is
/// large.
private struct ChannelText: View {
    let name: String
    let who: String

    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        if size.isAccessibilitySize {
            RowText(title: Text(verbatim: name), second: SecondLine(.words(who)))
        } else {
            let aside = Text(verbatim: who)
                .font(measures.font(.subheadline))
                .foregroundStyle(Paint.muted)
            RowText(title: Text("\(Text(verbatim: name))  \(aside)"), titleLines: 1)
        }
    }
}

/// Something new in a chat. It isn't amber: it doesn't wait for you.
private struct Unread: View {
    var body: some View {
        Circle()
            .fill(Paint.text)
            .frame(width: Fixed.unread, height: Fixed.unread)
    }
}
