import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

// Where a prompt's words go, and what stands over it: what sending starts,
// the bots you may mean, or what came of the last message (docs/spec-ios.md
// §5.4).

/// Whom a screen's prompt writes to.
@MainActor
struct Writer {
    let store: FactoryStore
    var talk: Talk
    var place: Writing
    /// Whether it's written on a screen that isn't its chat.
    var isPage = false
    /// What goes along as its last line, as the Mac writes it: where it was
    /// written.
    var from: String?
    /// Where its answer is, as that's said there.
    var at = "in the chat"
    /// The bot it's for, which is named at its start.
    var bot: String?
    /// The card it's about, which its hint says.
    var about: Int?
    /// Whether that card's own bot it is, which gets your words unnamed.
    var isItsOwn = false

    init(_ store: FactoryStore, talk: Talk, place: Writing) {
        (self.store, self.talk, self.place) = (store, talk, place)
    }

    /// On a page of the factory: to its chat.
    init(_ store: FactoryStore, from: String? = nil) {
        self.init(store, talk: .lead, place: .page)
        (isPage, at) = (true, store.leader.at(Leader.everyones))
        self.from = from
    }

    init(_ store: FactoryStore, onProject name: String) {
        self.init(store, talk: .project(name), place: .project)
        isPage = true
    }

    init(_ store: FactoryStore, onBot bot: String) {
        self.init(store)
        self.bot = bot
    }

    /// To the bot that asks, on its card.
    init(_ store: FactoryStore, to asker: Asker?) {
        self.init(store)
        guard let asker else { return }
        guard let card = asker.card else {
            bot = asker.bot
            return
        }
        (talk, about) = (.card(card), card)
        place = .card(asker.state, bot: asker.bot)
        (bot, at, isItsOwn) = (asker.bot, "on #\(card)", asker.isItsOwn)
    }

    /// The text as it's sent. A bot you named yourself isn't named twice, and
    /// what the Mac wouldn't take as words stays as it's written.
    func whole(_ text: String) -> String {
        var whole = text
        if let bot, !isItsOwn, !text.hasPrefix("/"), !text.hasPrefix("!"), !Self.names(bot, in: text) {
            whole = "@\(bot) \(text)"
        }
        return from.map { "\(whole)\n\($0)" } ?? whole
    }

    /// Whether `@qa` stands in it as a word: `@qa-two` is another bot.
    private static func names(_ bot: String, in text: String) -> Bool {
        text.ranges(of: "@\(bot)").contains { at in
            let before = text[..<at.lowerBound].last
            let after = text[at.upperBound...].first
            return before.map { !$0.isLetter && !$0.isNumber } ?? true
                && after.map { !$0.isLetter && !$0.isNumber && $0 != "-" } ?? true
        }
    }
}

/// What came of a message, where that isn't seen in a chat.
struct Landed: Equatable {
    let starts: Starts
    /// The chat a tap opens. None where there's nothing to see.
    var talk: Talk?

    /// None where the chat you're in says it.
    @MainActor
    init?(_ sent: Sent, of writer: Writer) {
        let leader = writer.store.leader
        switch sent {
        case .posted(let result):
            let went = Talk(place: result.message.channel, leader)
            guard writer.isPage || went != writer.talk else { return nil }
            // One that names a card may have gone to that card.
            let at = went == writer.talk ? writer.at : leader.at(result.message.channel)
            let isBusy = result.runs.contains { writer.store.isBusy($0.bot, but: $0.id) }
            self.init(
                starts: .sent(result.runs.map(\.bot), at, isBusy: isBusy), talk: went)
        case .refused(let words):
            guard writer.isPage else { return nil }
            self.init(starts: Starts(.words(flowing(words)), isBad: true))
        case .held:
            guard writer.isPage else { return nil }
            self.init(starts: Starts(.words("Not sent yet · it's \(writer.at)")), talk: writer.talk)
        case .unconfirmed:
            guard writer.isPage else { return nil }
            self.init(starts: Starts(.words("Not confirmed · it's \(writer.at)")), talk: writer.talk)
        }
    }

    private init(starts: Starts, talk: Talk? = nil) {
        (self.starts, self.talk) = (starts, talk)
    }
}

/// What stands over the prompt. Nothing, most of the time.
struct Over: View {
    let writer: Writer
    @Binding var text: String
    /// What the Mac said of the text as it was a moment ago.
    let preview: PostPreview?
    let landed: Landed?
    let leave: () -> Void

    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        let store = writer.store
        let bots = mentioned(in: text, bots: (store.bots.value ?? []).map(\.id))
        Group {
            if !bots.isEmpty {
                chips(bots)
            } else if let landed {
                sent(landed)
            } else if let starts = Starts.writing(text, writer.place, preview, store.leader) {
                StartsLine(starts: starts, looks: looks)
                    .padding(.horizontal, Space.xs)
                    .padding(.bottom, -Space.xs)
                    .onChange(of: starts, initial: true) { _, starts in
                        AccessibilityNotification.Announcement(starts.words).post()
                    }
            }
        }
        .padding(.bottom, Space.m)
    }

    private var looks: Looks { writer.store.looks }

    private func chips(_ bots: [String]) -> some View {
        ScrollView(.horizontal) {
            HStack(spacing: Space.s) {
                ForEach(bots, id: \.self) { bot in
                    Button {
                        name(bot)
                    } label: {
                        Chip(bot: bot, look: looks[bot])
                    }
                    .buttonStyle(ChipStyle())
                    // A touch can bring the keyboard back, which lifts the
                    // dock, and the button takes a finger that's no longer
                    // over it for one that left. A tap doesn't. Beside the
                    // button's own gesture and not before it, it would keep
                    // the row from scrolling.
                    .highPriorityGesture(TapGesture().onEnded { name(bot) })
                }
            }
            .padding(.horizontal, Space.l)
        }
        .scrollIndicators(.never)
        .padding(.horizontal, -Space.l)
    }

    /// Writes its name, once: the button and the tap may both say so.
    private func name(_ bot: String) {
        guard mentioned(in: text, bots: [bot]) == [bot] else { return }
        text = mentioning(bot, in: text)
    }

    @ViewBuilder
    private func sent(_ landed: Landed) -> some View {
        let line = StartsLine(starts: landed.starts, looks: looks, opens: landed.talk != nil)
            .padding(.horizontal, Space.xs)
            .onAppear { AccessibilityNotification.Announcement(landed.starts.words).post() }
        if let talk = landed.talk {
            Button {
                leave()
                whereabouts.open(talk)
            } label: {
                line
                    .frame(minHeight: Space.tap)
                    .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .padding(.bottom, -Space.m)
        } else {
            line
        }
    }
}

/// Asks the Mac what sending the text would start, once you've stopped typing
/// for a moment.
struct Previewed: ViewModifier {
    let writer: Writer?
    let text: String
    @Binding var preview: PostPreview?

    private static let pause: Duration = .milliseconds(300)

    func body(content: Content) -> some View {
        content.task(id: text) {
            guard let writer, !text.allSatisfy(\.isWhitespace) else {
                preview = nil
                return
            }
            try? await Task.sleep(for: Self.pause)
            guard !Task.isCancelled else { return }
            let said = await writer.store.preview(writer.whole(text), to: writer.talk)
            if !Task.isCancelled { preview = said }
        }
    }
}

extension Whereabouts {
    /// A chat comes in front, on the tab you're on.
    func open(_ talk: Talk) {
        switch talk {
        case .lead: push(.factorysChat)
        case .project(let name): push(.chat(name))
        case .card(let number): push(.card(number))
        case .bot(let bot): push(.old(bot))
        }
    }
}

private struct StartsLine: View {
    let starts: Starts
    let looks: Looks
    var opens = false

    @Environment(\.measures) private var measures

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Space.s) {
            if starts.isBad {
                Symbol.failed.drawn(beside: .subheadline, measures)
                    .foregroundStyle(Paint.failed)
                    .accessibilityHidden(true)
            } else if let bot = starts.bot {
                InlineFace(look: looks[bot], face: .subheadline)
            }
            words
                .type(.subheadline)
                .foregroundStyle(starts.isBad ? Paint.text : .muted)
                .frame(maxWidth: .infinity, alignment: .leading)
            if opens { Opens() }
        }
        .accessibilityElement(children: .combine)
    }

    private var words: Text {
        starts.parts.reduce(Text(verbatim: "")) { line, part in
            switch part {
            case .words(let words): Text("\(line)\(Text(verbatim: words))")
            case .name(let name): Text("\(line)\(Text(verbatim: name).foregroundStyle(Paint.text))")
            }
        }
    }
}

/// A chip's ground, which is another while a finger is on it.
private struct ChipStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .background {
                Capsule(style: .circular)
                    .fill(configuration.isPressed ? Paint.raised : .panel)
                    .animation(nil, value: configuration.isPressed)
            }
            .overlay {
                Capsule(style: .circular).strokeBorder(Paint.fieldEdge, lineWidth: Space.hair)
            }
            .contentShape(.capsule)
    }
}

private struct Chip: View {
    let bot: String
    let look: Look?

    var body: some View {
        HStack(spacing: Fixed.markRoom) {
            InlineFace(look: look, face: .subheadline)
            Text(verbatim: inALine(bot))
                .type(.subheadline)
                .foregroundStyle(Paint.text)
        }
        .padding(.horizontal, Fixed.chipSides)
        .frame(minHeight: Space.tap)
    }
}
