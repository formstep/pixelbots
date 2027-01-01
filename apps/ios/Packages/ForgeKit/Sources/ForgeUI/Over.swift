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
    /// What the screen it stands on makes of it.
    enum Target: Hashable {
        /// The chat you're in, and what the line over the prompt goes by.
        case chat(Talk, Writing)
        /// A page of the factory: its chat gets it. `from` goes along as its
        /// last line, as the Mac writes it: where it was written.
        case page(from: String? = nil)
        /// A project's page: its chat gets it.
        case project(String)
        /// A bot's page: the factory's chat gets it, for that bot.
        case bot(String)
        /// A page about a project or a card: the lead's chat gets it, and your
        /// words say what they're about.
        case about(Subject)
        /// What waits: the bot that asks gets it, on its card if it has one.
        case ask(Asker)
    }

    let store: FactoryStore
    let target: Target
    /// Only the local Mac's loaded project-file reader supplies this.
    var file: FileContext?

    init(_ store: FactoryStore, _ target: Target = .page(), file: FileContext? = nil) {
        (self.store, self.target, self.file) = (store, target, file)
    }

    var talk: Talk {
        switch target {
        case .chat(let talk, _): talk
        case .page, .bot, .about: .lead
        case .project(let name): .project(name)
        case .ask(let asker): asker.card.map(Talk.card) ?? .lead
        }
    }

    var place: Writing {
        switch target {
        case .chat(_, let place): place
        case .page, .bot, .about: .page
        case .project: .project
        case .ask(let asker): asker.card == nil ? .page : .card(asker.state, bot: asker.bot)
        }
    }

    /// Whether it's written on a screen that isn't its chat.
    var isPage: Bool {
        if case .chat = target { false } else { true }
    }

    /// Where its answer is, as that's said there.
    var at: String {
        switch target {
        case .chat, .project: "in the chat"
        case .page, .bot, .about: store.leader.at(Leader.everyones)
        case .ask(let asker): asker.card.map { "on #\($0)" } ?? store.leader.at(Leader.everyones)
        }
    }

    /// The bot it's for, which its hint says.
    var bot: String? {
        switch target {
        case .bot(let bot): bot
        case .ask(let asker): asker.bot
        case .chat, .page, .project, .about: nil
        }
    }

    /// The card it's about, which its hint says.
    var about: Int? {
        if case .ask(let asker) = target { asker.card } else { nil }
    }

    func modelRequest(_ text: String) -> ModelRequest? {
        #if os(macOS)
            guard store.isHere, file == nil, case .chat(.lead, _) = target else { return nil }
            return ModelRequest.read(text, bots: store.bots.value ?? [])
        #else
            return nil
        #endif
    }

    /// The text as it's sent, and as the Mac is asked about it before. A
    /// page's bot is named only where you name none outside code, a card's own
    /// bot gets your words unnamed, and what the Mac wouldn't take as words
    /// stays as it's written.
    func whole(_ draft: String) -> String {
        let text = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        if let request = modelRequest(text) { return request.command }
        if store.isHere, let file {
            switch target {
            case .project, .chat(.lead, _): return "\(text)\n\(file.line)"
            default: break
            }
        }
        if case .about(let subject) = target { return subject.whole(text) }
        if case .page(let from?) = target { return "\(text)\n\(from)" }
        guard let bot = named, !text.hasPrefix("/"), !text.hasPrefix("!") else { return text }
        return addressed(text, to: bot)
    }

    /// The bot whose name your words need to reach it.
    private var named: String? {
        switch target {
        case .bot(let bot): bot
        case .ask(let asker) where !asker.isItsOwn: asker.bot
        case .chat, .page, .project, .about, .ask: nil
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
        switch sent {
        case .posted: return nil // The window's receipt follows it onto pages.
        case .refused(let words):
            self.init(starts: Starts(.words(flowing(words)), isBad: true))
        case .held:
            self.init(starts: Starts(.words("Not sent yet")))
        case .unconfirmed:
            self.init(starts: Starts(.words("Not confirmed")))
        }
    }

    /// Why a command wasn't done.
    init(refused words: String) {
        self.init(starts: Starts(.words(words), isBad: true))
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
    /// Sends what's in the prompt.
    var send: () -> Void = {}
    /// Mac arrows, only when this prompt owns focus and no pop-up is open.
    var recall: (Bool) -> Bool = { _ in false }

    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.isDesk) private var isDesk
    /// The text at which you put the list away.
    @State private var closedAt: String?

    var body: some View {
        content
            .task(id: text.contains("#") ? referenceProjects : nil) {
                guard text.contains("#") else { return }
                writer.store.want(.projects)
                for project in referenceProjects { writer.store.want(.board(project: project)) }
            }
    }

    private var referenceProjects: [String] {
        (writer.store.projects.value ?? []).map(\.name)
    }

    @ViewBuilder private var content: some View {
        #if os(macOS)
            if isDesk, let offers, closedAt != text {
                VStack(spacing: 0) {
                    DeskOffers(offers: offers, store: writer.store) { text = offers.text(taking: $0) } take: {
                        text = offers.text(taking: $0)
                        if goesAtOnce { send() }
                    } close: {
                        closedAt = text
                    }
                    .padding(.bottom, Space.m)
                    if offers.isReference { line }
                }
            } else if isDesk {
                VStack(spacing: 0) { line }
                    .background { RecallKeys(move: recall) }
            } else {
                phoneLine
            }
        #else
            phoneLine
        #endif
    }

    private var phoneLine: some View {
        // Who starts stays in sight: a card's number belongs to the message.
        VStack(spacing: 0) {
            if let offers, offers.isReference {
                ReferenceChips(offers: offers, text: $text)
            }
            line
        }
    }

    private var offers: Offers? {
        guard writer.modelRequest(text.trimmingCharacters(in: .whitespacesAndNewlines)) == nil else { return nil }
        let store = writer.store
        return Offers(
            for: text, bots: (store.bots.value ?? []).map(\.id),
            projects: (store.projects.value ?? []).map(\.name), cards: store.referenceCards, isHere: store.isHere)
    }

    #if os(macOS)
        /// A bare reference, or a command with nothing missing.
        private var goesAtOnce: Bool {
            let store = writer.store
            if Reference.read(text, projects: referenceProjects, cards: store.referenceCards) != nil { return true }
            guard case .success = Called.read(
                text, bots: (store.bots.value ?? []).map(\.id),
                projects: (store.projects.value ?? []).map(\.name))
            else { return false }
            return true
        }
    #endif

    @ViewBuilder private var line: some View {
        let store = writer.store
        let bots = mentioned(in: text, bots: (store.bots.value ?? []).map(\.id))
        Group {
            if !bots.isEmpty, !isDesk {
                chips(bots).padding(.bottom, Space.m)
            } else if let landed {
                sent(landed)
                    .modifier(PromptTab())
                    .padding(.horizontal, Corner.field)
            } else if let request = writer.modelRequest(text.trimmingCharacters(in: .whitespacesAndNewlines)) {
                Text(verbatim: "Model settings · " + request.words)
                    .type(.subheadline).foregroundStyle(Paint.muted)
                    .padding(.horizontal, Corner.field).padding(.bottom, Space.m)
            } else if isDesk, text.hasPrefix("/") {
                CommandLine(text: text)
            } else if let starts = Starts.writing(text, writer.place, preview, store.leader) {
                StartsLine(starts: starts, looks: looks)
                    .modifier(PromptTab())
                    .padding(.horizontal, Corner.field)
                    .onChange(of: starts, initial: true) { _, starts in
                        AccessibilityNotification.Announcement(starts.words).post()
                    }
            }
        }
    }

    private var looks: Looks { writer.store.looks }

    private func chips(_ bots: [String]) -> some View {
        PhoneStrip(inset: Space.l) {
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
        }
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
            .hovered()
            .padding(.bottom, -Space.m)
        } else {
            line
        }
    }
}

/// What goes after the command you wrote out.
private struct CommandLine: View {
    let text: String

    var body: some View {
        let name = text.dropFirst().prefix { !$0.isWhitespace }
        let words = text.dropFirst(1 + name.count)
        if let command = Command(rawValue: name.lowercased()), case .words(let what) = command.takes,
            words.allSatisfy(\.isWhitespace)
        {
            Text(verbatim: "Now say \(what), then press Return.")
                .type(.subheadline)
                .foregroundStyle(Paint.muted)
                .lineLimit(1)
                .truncationMode(.tail)
                .frame(maxWidth: .infinity, alignment: .leading)
                .modifier(PromptTab())
                .padding(.horizontal, Corner.field)
        }
    }
}

/// Asks the Mac what sending the text would start, once you've stopped typing
/// for a moment.
struct Previewed: ViewModifier {
    let writer: Writer?
    let text: String
    @Binding var preview: PostPreview?

    @Environment(\.isDesk) private var isDesk

    private static let pause: Duration = .milliseconds(300)

    func body(content: Content) -> some View {
        content.task(id: writer?.whole(text)) {
            // The Mac app does those itself.
            guard let writer, !text.allSatisfy(\.isWhitespace), !(isDesk && text.hasPrefix("/")) else {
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

struct StartsLine: View {
    let starts: Starts
    let looks: Looks
    var opens = false
    var mark: Standing?
    var isFromOutside = false

    @Environment(\.measures) private var measures

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Space.s) {
            if isFromOutside {
                Symbol.warns.drawn(marking: .subheadline, measures)
                    .foregroundStyle(Paint.bad)
                    .accessibilityHidden(true)
            }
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
                .lineLimit(1)
                .truncationMode(.tail)
                .frame(maxWidth: .infinity, alignment: .leading)
            if let mark, let symbol = mark.mark {
                Symbol(symbol).drawn(marking: .subheadline, measures)
                    .foregroundStyle(Paint(markOf: mark))
                    .type(.subheadline)
                    .livingMarks(mark == .working)
                    .fixedSize()
                    .accessibilityHidden(true)
            }
            if opens { Opens() }
        }
        .accessibilityElement(children: .combine)
    }

    private var words: Text {
        starts.parts.reduce(Text(verbatim: "")) { line, part in
            switch part {
            case .words(let words): Text("\(line)\(Text(verbatim: words))")
            case .name(let name): Text("\(line)\(Text(verbatim: name).fontWeight(.semibold).foregroundStyle(Paint.text))")
            }
        }
    }
}

/// A chip's ground, which is another while a finger is on it.
struct ChipStyle: ButtonStyle {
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
