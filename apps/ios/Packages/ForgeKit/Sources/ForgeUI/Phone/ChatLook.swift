import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

// How a chat looks on a phone: the face of who answers and its name in the
// bar, a bot's words in bubbles at the leading edge, yours at the trailing
// one (apps/ios/DESIGN.md, A chat).

/// Who answers in a chat: the lead, a project's bots, or a card's bot.
struct ChatWho: Equatable {
    var looks: [Look?] = []
    var name: String
    var works = false
    /// The project whose cards the button at the top opens.
    var project: String?
    /// The bot whose page the face and the name open.
    var bot: String?

    @MainActor
    init(_ talk: Talk, _ store: FactoryStore, _ seen: Seen, card: CardInfo?) {
        switch talk {
        case .lead:
            let lead = store.lead
            looks = lead.map { [seen.looks[$0.id]] } ?? []
            name = lead.map { inALine($0.id) } ?? "Chat"
            works = lead.map(store.works) ?? false
            bot = lead?.id
        case .project(let project):
            let team = store.project(project)?.bots ?? []
            looks = team.prefix(3).map { seen.looks[$0] }
            name = inALine(project)
            self.project = project
        case .card:
            guard case .bot(let bot)? = card?.assignee else {
                name = seen.assignee(card?.assignee)
                looks = card == nil ? [] : [nil]
                return
            }
            looks = [seen.looks[bot]]
            name = inALine(bot)
            works = card?.standing == .known(.working)
            self.bot = seen.looks[bot] == nil ? nil : bot
        case .bot(let bot):
            looks = [seen.looks[bot]]
            name = inALine(bot)
        }
    }
}

/// Who answers, in the middle of a chat's bar: the faces and the name beside
/// them, in the row of the bar's buttons. One bot's opens its page.
struct ChatTitle: View {
    let who: ChatWho

    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        Group {
            if let bot = who.bot {
                Button { whereabouts.push(.bot(bot)) } label: { title }
                    .buttonStyle(.plain)
                    .accessibilityLabel(Text(verbatim: "\(who.name), opens its page"))
            } else {
                title
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel(Text(verbatim: who.name))
            }
        }
        .accessibilityAddTraits(.isHeader)
    }

    private var title: some View {
        let isOne = who.looks.count == 1
        return HStack(spacing: Space.s) {
            HStack(spacing: Space.xs) {
                ForEach(Array(who.looks.enumerated()), id: \.offset) { _, look in
                    FaceView(
                        look: look,
                        pixel: (isOne ? Phone.headFace : Phone.headFaces) / CGFloat(Pixels.width),
                        works: who.works, isAwake: isOne, isSquare: false)
                }
            }
            // As every bar's title: it measures itself by the size that's set.
            BarTitleView(title: who.name)
        }
        .frame(minWidth: Space.tap, minHeight: Space.tap)
        .contentShape(.rect)
    }
}

/// The lead's name at the leading edge of its one chat, as the other tabs
/// have theirs. It opens the lead's page.
private struct LeadName: View {
    let who: ChatWho

    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        Button {
            if let bot = who.bot { whereabouts.push(.bot(bot)) }
        } label: {
            Text(verbatim: who.name).type(.title3).foregroundStyle(Paint.text)
                .padding(.leading, Phone.pageInset - Space.l)
                .frame(minHeight: Space.tap)
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(verbatim: who.bot == nil ? who.name : "\(who.name), opens its page"))
        .accessibilityAddTraits(.isHeader)
    }
}

/// The button at a project's chat that opens its cards.
struct CardsButton: View {
    let project: String

    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        Button {
            whereabouts.push(.project(project))
        } label: {
            Symbol.projects.drawn(Fixed.discSymbol).foregroundStyle(Paint.text)
        }
        .accessibilityLabel(Text(verbatim: "\(inALine(project))'s cards"))
    }
}

extension View {
    /// A chat's bar on a phone: who answers, and for a project the way to
    /// its cards.
    @ViewBuilder
    func chatBar(_ who: ChatWho?, isLead: Bool) -> some View {
        if let who, isLead {
            toolbar {
                #if os(iOS)
                    ToolbarItem(placement: .topBarLeading) { LeadName(who: who).fixedSize() }
                        .sharedBackgroundVisibility(.hidden)
                #else
                    ToolbarItem(placement: .navigation) { LeadName(who: who) }
                #endif
            }
        } else if let who {
            toolbar {
                ToolbarItem(placement: .principal) { ChatTitle(who: who) }
                if let project = who.project {
                    ToolbarItem(placement: .primaryAction) { CardsButton(project: project) }
                }
            }
        } else {
            self
        }
    }
}

extension Reading {
    /// The bubbles some of its parts make: a new one where a paragraph, a code
    /// block or a table begins after a gap. A heading stays with what it
    /// heads, and a list with the line that leads to it.
    func bubbles(in some: Range<Int>) -> [Range<Int>] {
        var (bubbles, from) = ([Range<Int>](), some.lowerBound)
        for at in some.dropFirst() where parts[at].gap >= Space.m && !parts[at].isSetIn && !heads(at - 1) {
            bubbles.append(from..<at)
            from = at
        }
        return bubbles + [from..<some.upperBound]
    }

    private func heads(_ at: Int) -> Bool {
        if case .line(let line) = parts[at].block { line.isHeading } else { false }
    }

    /// Whether some of it needs the screen's whole width: code and tables.
    func needsRoom(in some: Range<Int>) -> Bool {
        parts[some].contains { if case .line = $0.block { false } else { true } }
    }
}

/// Some of what a bot wrote, on a phone: each paragraph a bubble of its own.
struct BotBubbles<Foot: View>: View {
    let reading: Reading
    let parts: Range<Int>
    let cards: Set<Int>
    /// What stands in the last bubble, under its words.
    @ViewBuilder let foot: Foot

    var body: some View {
        let bubbles = reading.bubbles(in: parts)
        VStack(alignment: .leading, spacing: Phone.bubbleGap) {
            ForEach(bubbles, id: \.lowerBound) { some in
                let isWide = reading.needsRoom(in: some)
                Narrowed(share: isWide ? 1 : Phone.bubbleShare) {
                    VStack(alignment: .leading, spacing: 0) {
                        MarkdownPiece(
                            reading: reading, parts: some, cards: cards, style: .inBubble,
                            isWide: isWide, startsTight: true
                        )
                        .equatable()
                        if some == bubbles.last { foot }
                    }
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.vertical, Fixed.bubbleWords)
                    .padding(.horizontal, Space.l)
                    .background(Paint.panel, in: .rect(cornerRadius: Corner.bubble))
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// Something that waits for you, where it arose in a chat: Forge's sentence
/// of it, and the way to its page. It has no answer of its own.
struct AskCard: View {
    let id: Int
    let what: String
    /// Whether it still waits.
    let waits: Bool

    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.measures) private var measures

    var body: some View {
        if waits {
            VStack(alignment: .leading, spacing: Space.m) {
                AskNotice(what: what, isBare: true)
                Button {
                    whereabouts.push(.ask(id))
                } label: {
                    Text("Read and answer")
                        .type(.subheadlineSemibold)
                        .foregroundStyle(Paint.onAccent)
                        .padding(.horizontal, Space.l)
                        .frame(minHeight: Fixed.disc)
                        .background(Paint.accentFill, in: .capsule)
                        .frame(minHeight: Space.tap)
                        .contentShape(.rect)
                }
                .buttonStyle(.plain)
            }
            .padding(.top, Space.m)
            .padding(.bottom, Space.xs)
            .padding(.horizontal, Space.l)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Paint.panel, in: .rect(cornerRadius: Corner.bubble))
        } else {
            AskNotice(what: what)
        }
    }
}
