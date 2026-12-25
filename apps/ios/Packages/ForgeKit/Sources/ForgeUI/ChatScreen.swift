import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// The lead's chat, a project's, a card, or a bot's old one
/// (docs/spec-ios.md §5.3, §5.8).
struct ChatScreen: View {
    let session: Session
    let store: FactoryStore
    let talk: Talk
    let tab: Tabs

    /// The folds that are open, by their message.
    @State private var opened: Set<String> = []
    @State private var position = ScrollPosition()
    @State private var isAtEnd = true
    /// Whether it stays at its newest line as that moves: until you scroll
    /// up, and again once you're back.
    @State private var follows = true
    @State private var isMoving = false
    @State private var isNearTop = false
    @State private var isWriting = false
    /// How much of the top the reach line and a card's head take, and how
    /// much of the fade under them there is.
    @State private var head: CGFloat = 0
    @State private var faded: CGFloat = 0
    /// How wide the text is.
    @State private var wide: CGFloat = 0
    /// What the Mac said of a stop it didn't do.
    @State private var notStopped: String?
    /// The address a tap asks about.
    @State private var asked: URL?

    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var size
    @Environment(\.accessibilityReduceMotion) private var isStill
    @Environment(\.openURL) private var openURL

    private static let longest = 12_000
    /// How much of a message is in view once it's seen: it may be higher than
    /// the screen.
    private static let glimpse = 0.01

    var body: some View {
        TimelineView(.periodic(from: .now, by: KeptUp.tick)) { _ in
            let clock = session.clock
            let seen = Seen(
                store, at: Moment(clock.now(), calendar: clock.calendar), isAway: session.reach != nil)
            screen(seen)
        }
        .modifier(KeptUp(store: store, needs: needs))
        .onChange(of: news, initial: true) { store.opened(talk) }
        .confirmationDialog(
            Text(verbatim: "Open \(asked?.absoluteString ?? "")?"),
            isPresented: Binding(get: { asked != nil }, set: { if !$0 { asked = nil } }),
            titleVisibility: .visible, presenting: asked
        ) { url in
            Button("Open in Safari") { openURL(url) }
            Button("Cancel", role: .cancel) {}
        }
    }

    // MARK: What it's made of

    private var chat: ChatStore { store.chat(talk) }

    private var card: CardDetail? {
        if case .card(let number) = talk { store[card: number].value } else { nil }
    }

    private var needs: Set<Need> {
        var needs: Set<Need> = [.bots, .projects, .runs, .asks, .boards, .chat(talk)]
        if case .card(let number) = talk { needs.insert(.card(number)) }
        // Which card starts after it.
        if let project = card?.card.project { needs.insert(.board(project: project)) }
        return needs
    }

    /// Grows with what comes while it's open, which is read then.
    private var news: Int { chat.messages.last?.seq ?? 0 }

    /// The Mac has no such card, and says so.
    private var isGone: Bool {
        guard case .card(let number) = talk, store[card: number].value == nil else { return false }
        return store[card: number].problem != nil
            && store.boards.value.map { !$0.contains { $0.numbers.contains(number) } } ?? false
    }

    private var problem: String? {
        let read =
            if case .card(let number) = talk { store[card: number].problem } else { nil as String? }
        return [chat.problem, read, notStopped].compactMap(\.self).first.map(flowing)
    }

    /// The ask of a card's run stands on the card, wherever its notice went.
    private var askOnCard: ApprovalInfo? {
        guard let run = card?.card.run?.number else { return nil }
        return store.asks.value?.first { $0.run == run }
    }

    private var waiting: Int { talk == .lead ? store.waiting : 0 }

    private var runs: [RunSummary] { store.runs(in: talk) }

    /// Nothing stands over what's new, so it begins at the top.
    private var isShort: Bool {
        chat.messages.isEmpty && chat.outgoing.isEmpty && chat.replies.isEmpty
    }

    /// The chat opens at its newest line. A card nothing has worked on yet
    /// opens at what it asks for.
    private var startsAtTop: Bool {
        guard let card = card?.card else { return isShort || isGone }
        return card.run == nil && runs.isEmpty
    }

    private var bots: Set<String> { Set((store.bots.value ?? []).map(\.id)) }

    private var cards: Set<Int> { Set((store.boards.value ?? []).flatMap(\.numbers)) }

    // MARK: The screen

    private func screen(_ seen: Seen) -> some View {
        let isPinned = !size.isAccessibilitySize
        return ScrollView {
            LazyVStack(alignment: .leading, spacing: Space.xxl) {
                if !isPinned, let card, !isGone { cardHead(card, seen) }
                content(seen)
            }
            .padding(.horizontal, Space.margin)
            .padding(.top, Space.s)
            .padding(.bottom, Space.xxl)
        }
        .defaultScrollAnchor(startsAtTop ? .top : .bottom)
        .scrollPosition($position)
        .scrollDismissesKeyboard(.immediately)
        .scrollEdgeEffectHidden(true, for: [.top, .bottom])
        .onScrollGeometryChange(for: CGFloat.self) { $0.faded } action: { faded = $1 }
        .onScrollGeometryChange(for: Bool.self) { $0.isAtEnd } action: { isAtEnd = $1 }
        .onScrollGeometryChange(for: Bool.self) { $0.isNearTop } action: { isNearTop = $1 }
        .onScrollGeometryChange(for: CGFloat.self) { $0.offEnd } action: { _, off in
            // The rows it hasn't drawn yet have a guessed height: where that
            // was wrong it would stand past its end, or before it.
            if !isMoving { keepsEnd(off) }
        }
        .onScrollPhaseChange { _, phase, context in
            isMoving = phase != .idle
            switch phase {
            case .interacting: follows = false
            case .idle:
                follows = follows || context.geometry.isAtEnd
                keepsEnd(context.geometry.offEnd)
            default: break
            }
        }
        // Coming near the top reads what's before it.
        .onChange(of: Top(isNear: isNearTop, seq: chat.messages.first?.seq), initial: true) { _, top in
            if top.isNear, chat.hasOlder { Task { await store.readOlder(in: talk) } }
        }
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: {
            wide = $0 - Space.margin - Space.margin
        }
        .overlay(alignment: .bottom) {
            if !isAtEnd, waiting == 0 {
                NewestButton(act: toEnd)
                    .padding(.bottom, Space.m)
                    .transition(.opacity)
            }
        }
        .animation(isStill ? nil : Motion.fade, value: isAtEnd)
        .safeAreaInset(edge: .top, spacing: 0) {
            TopEdge(faded: faded) { top(seen, isPinned: isPinned) }
                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { head = $0 }
        }
        .docked(hint, writer, under: head, isWriting: $isWriting)
        .background(Paint.canvas)
        .environment(\.openURL, OpenURLAction { open($0) })
        .animation(isStill ? nil : Motion.fade, value: session.reach == nil)
        .onChange(of: chat.outgoing.last?.id) { old, new in
            // What you just wrote is what you want to see.
            if new != nil, new != old { toEnd() }
        }
        .onChange(of: whereabouts.toTop[tab]) { if talk == .lead { toEnd() } }
        .onChange(of: whereabouts.toWaiting) { if talk == .lead { toEnd() } }
        .onChange(of: waiting) { if waiting == 0 { whereabouts.seesWaiting = false } }
        .onDisappear { if talk == .lead { whereabouts.seesWaiting = false } }
    }

    private func keepsEnd(_ off: CGFloat) {
        guard follows, !startsAtTop, abs(off) > 1 else { return }
        position.scrollTo(edge: .bottom)
    }

    private struct Top: Equatable {
        let isNear: Bool
        let seq: Int?
    }

    private func toEnd() {
        follows = true
        withAnimation(isStill ? nil : .default) { position.scrollTo(edge: .bottom) }
    }

    private func open(_ url: URL) -> OpenURLAction.Result {
        if url.scheme == Ink.card, let number = Int(url.absoluteString.dropFirst(Ink.card.count + 1)) {
            if talk != .card(number) { whereabouts.push(.card(number)) }
        } else {
            asked = url
        }
        return .handled
    }

    @ViewBuilder
    private func top(_ seen: Seen, isPinned: Bool) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            if let reach = session.reach {
                ChatReach(reach: reach, calendar: session.clock.calendar)
            }
            if let problem, !isGone {
                FailureLine(words: problem) {
                    notStopped = nil
                    session.retry(needs)
                }
            }
            // It goes while you write, as the tabs do.
            if isPinned, !isWriting, let card, !isGone {
                Button {
                    withAnimation(isStill ? nil : .default) { position.scrollTo(edge: .top) }
                } label: {
                    cardHead(card, seen)
                }
                .buttonStyle(.plain)
            }
        }
        .padding(.horizontal, Space.margin)
    }

    private func cardHead(_ detail: CardDetail, _ seen: Seen) -> some View {
        CardHead(
            card: detail.card, then: seen.next(after: detail.card), leader: store.leader,
            sparks: seen.sparks)
    }

    // MARK: Its lines

    @ViewBuilder
    private func content(_ seen: Seen) -> some View {
        if isGone, case .card(let number) = talk {
            EmptyLine("Card #\(String(number)) isn't there any more.")
        } else if !chat.isSettled {
            if session.reach == nil { Skeleton() }
        } else {
            if let card { asksFor(card, seen) }
            let messages = chat.messages
            let lines = chatLines(
                chat.words, runs: runs, waiting: Set((store.asks.value ?? []).map(\.id)),
                foldsRuns: card != nil, at: seen.moment)
            let recent = lines.firstIndex { ($0.seq ?? 0) >= chat.opensAt } ?? 0
            // The day over it goes with it.
            let from = recent > 0 && lines[recent - 1].isDay ? recent - 1 : recent
            if isShort, card?.card.description?.isEmpty ?? true { nothing }
            ForEach(Array(lines[..<from])) { line in
                // One view for each line, so that a long chat isn't built
                // whole to count them.
                VStack(alignment: .leading, spacing: Space.xxl) {
                    view(line, lines, messages, seen)
                }
            }
            // What it opens with is one row, laid out whole: where a lazy
            // stack guesses the height of long messages, a chat that opens
            // at its end can open on nothing.
            VStack(alignment: .leading, spacing: Space.xxl) {
                newest(Array(lines[from...])) { line in
                    view(line, lines, messages, seen)
                }
            }
        }
    }

    /// The newest lines, and under them what isn't sent yet, the runs without
    /// a word, and what waits.
    @ViewBuilder
    private func newest(
        _ lines: [ChatLine], @ViewBuilder _ view: @escaping (ChatLine) -> some View
    ) -> some View {
        let atEnd = Array(lines.suffix(while: \.isNamed))
        ForEach(Array(lines.dropLast(atEnd.count)), content: view)
        ForEach(chat.outgoing) { message in
            OutgoingView(
                message: message, bots: bots, wide: wide, isConnected: store.isConnected
            ) {
                Task { _ = await store.sendAgain(message.id, in: talk) }
            } delete: {
                chat.delete(message.id)
            }
        }
        ForEach(atEnd, content: view)
        if waiting > 0 {
            WaitingRow(count: waiting)
                .onScrollVisibilityChange { whereabouts.seesWaiting = $0 }
        }
    }

    @ViewBuilder private var nothing: some View {
        if talk == .lead, let lead = store.leader.called {
            EmptyLine("Nothing here yet. Tell \(lead) what you want built.")
        } else {
            EmptyLine("Nothing here yet.")
        }
    }

    /// The first message of a card is what it asks for.
    @ViewBuilder
    private func asksFor(_ detail: CardDetail, _ seen: Seen) -> some View {
        if let words = detail.card.description, !words.isEmpty {
            switch detail.descriptionBy {
            case .you: Bubble(text: words, bots: bots, wide: wide)
            case .bot(let bot):
                VStack(alignment: .leading, spacing: Space.m) {
                    Who(name: store.leader.shown(bot), look: seen.sparks[bot],
                        time: detail.card.createdAtMs.map(seen.moment.when))
                    MarkdownView(text: words, cards: cards).equatable()
                }
            case .forge, .other: MarkdownView(text: words, cards: cards).equatable()
            }
        }
    }

    @ViewBuilder
    private func view(
        _ line: ChatLine, _ lines: [ChatLine], _ messages: [MessageInfo], _ seen: Seen
    ) -> some View {
        switch line {
        case .writing(let id):
            if let reply = chat.replies.first(where: { $0.id == id }) {
                writing(reply, messages, seen)
            }
        case .live(let run, let isNamed):
            let ask = askOnCard.flatMap { $0.run == run.number ? $0 : nil }
            if let ask, !lines.contains(where: { $0.isNotice(of: ask.id) }) {
                AskNotice(what: ask.notice(store.leader))
            }
            live(run, isNamed: isNamed && ask == nil, isSaid: ask != nil, seen)
        case .day(let day): DayLine(day: day)
        case .yours(let message):
            VStack(alignment: .trailing, spacing: Space.s) {
                Bubble(
                    text: message.text, bots: bots, time: seen.moment.when(message.tsMs), wide: wide)
                if let note = chat.notes[message.id], runs.contains(where: \.isActive) {
                    ForgeLine(words: flowing(note))
                        .fixedSize(horizontal: false, vertical: true)
                        .multilineTextAlignment(.trailing)
                }
            }
        case .bots(let message, let earlier): said(message, earlier, messages, seen)
        case .forges(let message): ForgeLine(words: flowing(message.text))
        case .asks(_, _, let what): AskNotice(what: what)
        case .ended(let run):
            ForgeLine(
                standing: run.standing,
                words: run.ending(stoppedHere: chat.stopped[run.id], seen.moment)
            )
            // It's the last of what stands over it.
            .padding(.top, Space.m - Space.xxl)
        }
    }

    private func said(
        _ message: MessageInfo, _ earlier: [MessageInfo], _ messages: [MessageInfo], _ seen: Seen
    ) -> some View {
        VStack(alignment: .leading, spacing: Space.m) {
            Who(
                name: store.leader.shown(message.author), look: seen.sparks[message.author],
                time: seen.moment.when(message.tsMs))
            fold(
                store.steps(of: message, among: messages), earlier, id: message.replyId
            ) { store.steps(of: $0, among: messages) }
            words(message)
        }
        .onScrollVisibilityChange(threshold: Self.glimpse) { isSeen in
            if isSeen { wantSteps(of: message.runId) }
        }
    }

    @ViewBuilder
    private func words(_ message: MessageInfo) -> some View {
        let count = message.text.count
        let isLong = count > Self.longest
        let text = isLong ? String(message.text.prefix(Self.longest)) : message.text
        VStack(alignment: .leading, spacing: 0) {
            MarkdownView(text: text, cards: cards).equatable()
            if isLong {
                Button {
                    whereabouts.push(.message(talk, message.id))
                } label: {
                    ShowAll(words: "Show all \(count.formatted(.number.locale(Forges.english))) characters")
                }
                .buttonStyle(.plain)
            }
        }
    }

    private func writing(
        _ reply: Reply, _ messages: [MessageInfo], _ seen: Seen
    ) -> some View {
        let run = runs.first { $0.id == reply.runId }
        // Nobody knows how a run goes on that isn't listed yet.
        let goesOn = run?.isActive ?? true
        return VStack(alignment: .leading, spacing: Space.m) {
            Who(
                name: store.leader.shown(reply.bot), look: seen.sparks[reply.bot],
                time: run.map { seen.moment.when($0.createdAtMs) },
                isWriting: goesOn && !seen.isAway)
            fold(store.steps(of: reply, among: messages), [], id: reply.id) { _ in [] }
            MarkdownView(text: reply.text, isWriting: goesOn && !seen.isAway, cards: cards)
                .equatable()
            if let run, run.endedShort {
                ForgeLine(
                    standing: run.standing,
                    words: run.ending(stoppedHere: chat.stopped[run.id], seen.moment))
            }
        }
        .onScrollVisibilityChange(threshold: Self.glimpse) { isSeen in
            if isSeen { store.want(.run(reply.run)) }
        }
    }

    @ViewBuilder
    private func fold(
        _ steps: [Step], _ earlier: [MessageInfo], id: String,
        ofEarlier: @escaping (MessageInfo) -> [Step]
    ) -> some View {
        if !steps.isEmpty || !earlier.isEmpty {
            Fold(
                steps: steps, earlier: earlier, stepsOfEarlier: ofEarlier, cards: cards,
                isOpen: opened.contains(id)
            ) {
                withAnimation(isStill ? Motion.fade : .snappy) {
                    if opened.remove(id) == nil { opened.insert(id) }
                }
            }
        }
    }

    private func wantSteps(of run: String?) {
        guard let run, let number = store.runs.value?.first(where: { $0.id == run })?.number
        else { return }
        store.want(.run(number))
    }

    /// `isSaid` is whether a notice over it says already that it asks you.
    private func live(
        _ run: RunSummary, isNamed: Bool, isSaid: Bool, _ seen: Seen
    ) -> some View {
        LiveLine(
            standing: isSaid ? nil : run.standing,
            time: isSaid ? nil : seen.lasted(since: run.createdAtMs),
            bot: store.leader.shown(run.bot), look: seen.sparks[run.bot], isNamed: isNamed,
            canStop: store.isConnected
        ) {
            notStopped = await store.stop(run)
        }
    }

    // MARK: The prompt

    private var writer: Writer? {
        switch talk {
        case .lead: Writer(store, talk: talk, place: .leadsChat)
        case .project: Writer(store, talk: talk, place: .elsewhere)
        case .card: Writer(store, talk: talk, place: .card(isFinished: isFinished))
        case .bot: nil
        }
    }

    /// Its bot is done with it, and it's yours to look at.
    private var isFinished: Bool {
        guard let card = card?.card else { return false }
        let runs = card.run.map { [.known(.queued), .known(.running), .known(.waiting)].contains($0.status) }
        return runs != true && [.known(.review), .known(.done)].contains(card.shownIn.actsAs)
    }

    private var hint: Hint? {
        let ask = Hint(store.leader, bots: store.bots.value)
        guard case .card = talk, !isGone else {
            if case .bot = talk { return nil }
            return ask
        }
        guard let card = card?.card, case .bot(let bot) = card.assignee else { return ask }
        if isFinished { return .missing }
        return (card.waitsFor ?? []).isEmpty ? .write(store.leader.shown(bot)) : .note
    }
}

/// Forge's words are English, whatever language the phone is in.
enum Forges {
    static let english = Locale(identifier: "en_US")
}

extension Array {
    /// The last of them that are all so.
    fileprivate func suffix(while isSo: (Element) -> Bool) -> ArraySlice<Element> {
        self[(lastIndex { !isSo($0) }.map { $0 + 1 } ?? startIndex)...]
    }
}

extension ScrollGeometry {
    /// How far the end of what's shown is past the last line. Nothing where
    /// all of it fits.
    fileprivate var offEnd: CGFloat {
        guard contentSize.height > containerSize.height else { return 0 }
        return visibleRect.maxY - contentInsets.bottom - contentSize.height
    }

    /// Within a screen of the first line.
    fileprivate var isNearTop: Bool {
        contentOffset.y + contentInsets.top < containerSize.height
    }

    /// Whether the last line is in view, or nearly.
    fileprivate var isAtEnd: Bool {
        visibleRect.maxY - contentInsets.bottom >= contentSize.height - Space.tap
    }
}

extension ChatLine {
    /// The number of its message, if it's one.
    fileprivate var seq: Int? {
        switch self {
        case .yours(let message), .forges(let message), .bots(let message, _): message.seq
        case .day, .writing, .live, .asks, .ended: nil
        }
    }

    fileprivate var isDay: Bool {
        if case .day = self { true } else { false }
    }

    /// A run without a word stands under what you're sending.
    fileprivate var isNamed: Bool {
        if case .live(_, let isNamed) = self { isNamed } else { false }
    }

    fileprivate func isNotice(of ask: Int) -> Bool {
        if case .asks(_, let id, _) = self { id == ask } else { false }
    }
}

extension Seen {
    /// The card that starts once this one is done.
    func next(after card: CardInfo) -> Int? {
        let cards = card.project.flatMap { store[board: $0].value?.cards } ?? []
        return cards.first { ($0.waitsFor ?? []).contains(card.number) }?.number
    }
}

/// Back to the newest line.
private struct NewestButton: View {
    let act: () -> Void

    var body: some View {
        Button(action: act) {
            Symbol.newest.image
                .font(.system(size: Fixed.discSymbol, weight: .medium))
                .foregroundStyle(Paint.text)
                .frame(width: Space.tap, height: Space.tap)
                .contentShape(.circle)
        }
        .buttonStyle(.plain)
        .glassEffect(.regular.interactive(), in: .circle)
        .accessibilityLabel("To the newest message")
    }
}

/// The reach line in a chat. It opens at its end, so the line stays under
/// the bar at every size, and where it'd fill the screen it folds to its
/// first line.
private struct ChatReach: View {
    let reach: Reach
    let calendar: Calendar

    @State private var isOpen = false
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        let words = reach.words(in: calendar)
        if size.isAccessibilitySize, !words.isEmpty {
            Button {
                isOpen.toggle()
            } label: {
                HStack(alignment: .firstTextBaseline, spacing: Space.m) {
                    VStack(alignment: .leading, spacing: Space.xs) {
                        Text(verbatim: reach.head)
                            .type(.body)
                            .foregroundStyle(Paint.text)
                        if isOpen {
                            Text(verbatim: words)
                                .type(.subheadline)
                                .foregroundStyle(Paint.muted)
                        }
                    }
                    .multilineTextAlignment(.leading)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    let symbol = isOpen ? Symbol.menu : .opens
                    symbol.image
                        .font(symbol.font(beside: .subheadline, measures))
                        .foregroundStyle(Paint.muted)
                }
                .padding(.vertical, Space.m)
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityLabel(Text(verbatim: "\(reach.head). \(words)"))
        } else {
            ReachLine(reach: reach, calendar: calendar)
        }
    }
}

/// A card's title, and where it stands.
struct CardHead: View {
    let card: CardInfo
    /// The card that starts once it's done.
    let then: Int?
    let leader: Leader
    let sparks: Sparks

    @Environment(\.measures) private var measures

    var body: some View {
        VStack(alignment: .leading, spacing: Space.xs) {
            Text(verbatim: held(inALine(card.title)))
                .type(.headline)
                .foregroundStyle(Paint.text)
            stands
                .type(.subheadline)
                .foregroundStyle(Paint.muted)
        }
        .multilineTextAlignment(.leading)
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.bottom, Space.s)
        .contentShape(.rect)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: "\(inALine(card.title)), \(facts.joined(separator: ", "))"))
        .accessibilityAddTraits(.isHeader)
    }

    /// Its column, who it's for, and what holds it or what it holds.
    private var facts: [String] {
        let who =
            switch card.assignee {
            case .bot(let bot): leader.shown(bot)
            case .you: "you"
            case .forge: "Forge"
            case .other(let word): inALine(word)
            case nil: "no bot yet"
            }
        let waits = (card.waitsFor ?? []).map { "#\($0)" }.joined(separator: ", ")
        let rest = waits.isEmpty ? then.map { "then #\($0) starts" } : "waits for \(waits)"
        return [inALine(card.shownIn.name), who, rest].compactMap(\.self)
    }

    private var stands: Text {
        let words = facts.map { Text(verbatim: $0) }
        let line = words.dropFirst().enumerated().reduce(words[0]) { line, fact in
            guard fact.offset == 0, case .bot(let bot) = card.assignee else {
                return Text("\(line) · \(fact.element)")
            }
            let spark = Text.spark(sparks[bot], measures, in: .subheadline)
            return Text("\(line) · \(spark)\u{A0}\(fact.element)")
        }
        return line
    }
}

/// One message whole, that's too long for its chat.
struct MessageScreen: View {
    let store: FactoryStore
    let talk: Talk
    let id: String

    var body: some View {
        ScrollView {
            if let message = store.chat(talk).messages.first(where: { $0.id == id }) {
                MarkdownView(text: message.text)
                    .equatable()
                    .padding(.horizontal, Space.margin)
                    .padding(.vertical, Space.s)
            }
        }
        .docked(nil)
        .background(Paint.canvas)
    }
}
