import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// The factory's chat, a project's, a card, or a bot's old one
/// (docs/spec-ios.md §5.3, §5.8).
struct ChatScreen: View {
    let session: Session
    let store: FactoryStore
    let talk: Talk

    /// The folds that are open, by their message.
    @State private var opened: Set<String> = []
    @State private var scroll = ChatScroll()
    @State private var previous = PreviousMessage()
    @State private var reservesLane = false
    @State private var viewportRoom = CGFloat.infinity
    @State private var chromeRoom = CGFloat.infinity
    @State private var candidateHead: CGFloat = 0
    @State private var landing: String?
    @AccessibilityFocusState private var focusedMessage: String?
    @State private var isWriting = false
    /// How much of the top the reach line and a card's head take, and how
    /// much of the fade under them there is.
    @State private var head: CGFloat = 0
    @State private var readings = Readings()
    /// How wide the text is.
    @State private var wide: CGFloat = 0
    /// What the Mac said of a stop it didn't do.
    @State private var notStopped: String?

    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var size
    @Environment(\.accessibilityReduceMotion) private var isStill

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

    /// Whether it's done, if Forge asks that of this card.
    private var asksIfDone: ApprovalInfo? {
        guard case .card(let number) = talk else { return nil }
        return store.askIfDone(ofCard: number)
    }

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

    /// Evaluate the unsuppressed candidate, even when chrome has to scroll
    /// or navigation is invisible. Suppression cannot make itself oscillate.
    private var hasReadableRoom: Bool {
        viewportRoom - max(0, candidateHead - head) >= measures.scale(.reading).line + Space.l + Space.xxl
    }

    private var canFindPrevious: Bool {
        if let candidate = previous.candidate,
            candidate != PreviousMessage.description || !chat.hasOlder { return true }
        return chat.hasOlder && store.isConnected
    }

    private var needsLane: Bool {
        scroll.browses && (previous.candidate != nil || chat.hasOlder || previous.state != .idle)
    }

    private func findPrevious() {
        scroll.browse()
        previous.find(in: store, talk: talk)
    }

    private func toNewest() {
        previous.cancel()
        landing = nil
        scroll.toEnd(isStill: isStill)
    }

    // MARK: The screen

    private func screen(_ seen: Seen) -> some View {
        let isPinned = !size.isAccessibilitySize
        return ScrollView {
            // Each thing has the room to the next under it, as the pieces of
            // a long message have none between them.
            LazyVStack(alignment: .leading, spacing: 0) {
                if !isPinned, let card, !isGone { cardHead(card, seen).apart() }
                content(seen)
            }
            .scrollTargetLayout()
            .padding(.horizontal, Space.margin)
            .padding(.top, Space.s)
            .opacity(hasReadableRoom ? 1 : 0)
            .allowsHitTesting(hasReadableRoom)
            .accessibilityHidden(!hasReadableRoom)
        }
        // Insets have already reduced the proposed view size here; taking
        // them off again would hide readable chats on smaller phones.
        .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: {
            viewportRoom = $0.height
            scroll.viewport($0)
            if let landing { finishLanding(landing) }
        }
        .defaultScrollAnchor(startsAtTop ? .top : .bottom)
        // One that fits starts under the bar, with the room at its foot.
        .defaultScrollAnchor(.top, for: .alignment)
        .scrollPosition($scroll.position)
        .scrollDismissesKeyboard(.immediately)
        .scrollEdgeEffectHidden(true, for: [.top, .bottom])
        // All of it in one: while a long chat opens SwiftUI drops some of
        // several changes in a frame, and a value of its own that then stays
        // the same is never told again.
        .onScrollGeometryChange(for: ScrollGeometry.self) { $0 } action: {
            scroll.stands($1, startsAtTop: startsAtTop)
            if let landing { finishLanding(landing) }
        }
        .onScrollPhaseChange { _, phase, context in
            if phase == .interacting {
                previous.cancel()
                landing = nil
            }
            scroll.moves(phase, in: context.geometry, startsAtTop: startsAtTop)
            if phase == .idle, let landing { finishLanding(landing) }
        }
        // Coming near the top reads what's before it.
        .onChange(of: Top(isNear: scroll.browses && scroll.isNearTop, seq: chat.messages.first?.seq), initial: true) { _, top in
            if top.isNear, scroll.browses, chat.hasOlder, !previous.ownsPaging {
                Task { await store.readOlder(in: talk) }
            }
        }
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: {
            wide = $0 - Space.margin - Space.margin
        }
        .overlay(alignment: .bottom) { ChatFade() }
        .safeAreaInset(edge: .bottom, spacing: 0) {
            if !scroll.isAtEnd, !scroll.follows {
                NewestButton(act: toNewest)
                    .padding(.top, Space.m)
                    .opacity(hasReadableRoom ? 1 : 0)
                    .allowsHitTesting(hasReadableRoom)
                    .accessibilityHidden(!hasReadableRoom)
                    .frame(maxWidth: .infinity)
                    .background(Paint.canvas)
                    .transition(.opacity)
            }
        }
        .animation(isStill ? nil : Motion.fade, value: scroll.isAtEnd)
        .padding(.top, head)
        .overlay(alignment: .top) {
            TopEdge(faded: reservesLane ? 0 : scroll.faded) {
                ChatChrome(room: chromeRoom, candidate: $candidateHead) { top(seen, isPinned: isPinned) }
            }
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { head = $0 }
        }
        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { chromeRoom = $0 }
        .docked(hint, writer, under: head, isWriting: $isWriting)
        .background(Paint.canvas)
        .modifier(OpensCards(talk: talk))
        .environment(\.isMacAway, seen.isAway)
        .animation(isStill ? nil : Motion.fade, value: session.reach == nil)
        .onChange(of: chat.outgoing.last?.id) { old, new in
            // What you just wrote is what you want to see.
            if new != nil, new != old { toNewest() }
        }
        .onChange(of: needsLane) { if needsLane { reservesLane = true } }
        .onChange(of: scroll.browses) { if !scroll.browses { reservesLane = false } }
        .animation(isStill ? nil : Motion.fade, value: scroll.showsPrevious)
        .onChange(of: previous.state) { announceSearch($1) }
        .onDisappear { previous.cancel(); landing = nil }
    }

    private struct Top: Equatable {
        let isNear: Bool
        let seq: Int?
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
                    previous.cancel()
                    scroll.toTop(isStill: isStill)
                } label: {
                    cardHead(card, seen)
                }
                .buttonStyle(.plain)
            }
            if reservesLane {
                PreviousLane(
                    state: previous.state,
                    showsButton: scroll.showsPrevious && (canFindPrevious || chat.hasOlder),
                    isReadable: hasReadableRoom, canFind: canFindPrevious,
                    isAway: session.reach != nil, find: findPrevious)
            }
        }
        .padding(.horizontal, Space.margin)
    }

    private func announceSearch(_ state: PreviousMessage.State) {
        let words: String
        switch state {
        case .idle: return
        case .looking: words = String(localized: "Looking for your previous message")
        case .none: words = String(localized: "No earlier message of yours here.")
        case .more(let count): words = String(localized: "None in \(count.formatted(.number.locale(Forges.english))) older messages.")
        case .failed(let why): words = why
        }
        AccessibilityNotification.Announcement(words).post()
    }

    private func cardHead(_ detail: CardDetail, _ seen: Seen) -> some View {
        CardHead(
            card: detail.card, then: seen.next(after: detail.card), looks: seen.looks)
    }

    // MARK: Its lines

    @ViewBuilder
    private func content(_ seen: Seen) -> some View {
        if isGone, case .card(let number) = talk {
            EmptyLine("Card #\(String(number)) isn't there any more.").apart()
        } else if !chat.isSettled {
            if session.reach == nil { Skeleton(hasLead: false).apart() }
        } else {
            if let card { asksFor(card, seen) }
            let messages = chat.messages
            let lines = chatLines(
                chat.words, runs: runs, waiting: Set((store.asks.value ?? []).map(\.id)),
                foldsRuns: card != nil, at: seen.moment)
            let rows = ChatRow.all(lines) { reading($0, seen) }
            let hasDescription = !(card?.card.description?.isEmpty ?? true)
            let ids = (hasDescription ? [PreviousMessage.description] : []) + rows.map(\.id)
            let yours = Set(rows.compactMap { row in
                if case .yours = row.line { row.id } else { nil as String? }
            }).union(descriptionIsYours ? [PreviousMessage.description] : [])
            let readingPosition = ChatReadingPosition(
                rows: ids, yours: yours, first: scroll.firstVisible, startsAbove: scroll.startsAbove)
            let ready = previous.destination.flatMap { ids.contains($0) ? $0 : nil }
            let recent = rows.firstIndex { $0.id == scroll.opensWith } ?? rows.opening
            // The day over it goes with it.
            let from = recent > 0 && rows[recent - 1].line.isDay ? recent - 1 : recent
            if isShort, card?.card.description?.isEmpty ?? true { nothing.apart() }
            let pages = ChatPage.all(rows[..<from]) + [
                ChatPage(rows: rows[from...], id: .newest, isNewest: true)
            ]
            ChatHistory(pages: pages) { row in
                view(row, lines, messages, seen)
            } newest: {
                // The last ones, as many as fill the screen, are laid out
                // whole. Older groups stay lazy and bounded.
                newest(Array(rows[from...])) { row in
                    view(row, lines, messages, seen)
                } asks: {
                    if let ask = asksIfDone, !lines.contains(where: { $0.isNotice(of: ask.id) }) {
                        AskNotice(what: ask.notice(store.leader)).apart()
                    }
                }
            }
            .onChange(of: ids, initial: true) { scroll.laysOut($1) }
            .onChange(of: readingPosition, initial: true) { _, position in
                previous.sees(position.rows, yours: position.yours, first: position.first,
                              startsAbove: position.startsAbove)
            }
            .onChange(of: ready, initial: true) { _, id in
                guard let id, landing != id else { return }
                // Returning room must not itself initiate a delayed landing.
                guard hasReadableRoom else { previous.cancel(); return }
                landing = id
                if let page = pages.first(where: { $0.rows.contains(where: { $0.id == id }) }) {
                    scroll.toMessage(page.id, isStill: isStill)
                } else {
                    scroll.toMessage(id, isStill: isStill)
                }
            }
            // They stay the same ones while it's open, so that nothing moves.
            .onChange(of: rows.indices.contains(recent) ? rows[recent].id : nil, initial: true) {
                scroll.opensWith = $1
            }
        }
    }

    /// The newest lines, and under them whether it's done, what isn't sent
    /// yet, and the runs without a word.
    @ViewBuilder
    private func newest(
        _ rows: [ChatRow], @ViewBuilder _ view: @escaping (ChatRow) -> some View,
        @ViewBuilder asks: () -> some View
    ) -> some View {
        let atEnd = Array(rows.suffix(while: \.line.isNamed))
        ForEach(Array(rows.dropLast(atEnd.count)), content: view)
        asks()
        ForEach(chat.outgoing) { message in
            OutgoingView(
                message: message, bots: bots, wide: wide, isConnected: store.isConnected
            ) {
                Task { _ = await store.sendAgain(message.id, in: talk) }
            } delete: {
                chat.delete(message.id)
            }
            .apart()
        }
        ForEach(atEnd, content: view)
    }

    @ViewBuilder private var nothing: some View {
        if talk == .lead, let lead = store.leader.called {
            EmptyLine("Nothing here yet. Tell \(lead) what you want built.")
        } else {
            EmptyLine("Nothing here yet.")
        }
    }

    private var descriptionIsYours: Bool {
        guard let card, !(card.card.description?.isEmpty ?? true) else { return false }
        if case .you = card.descriptionBy { return true }
        return false
    }

    /// The first message of a card is what it asks for.
    @ViewBuilder
    private func asksFor(_ detail: CardDetail, _ seen: Seen) -> some View {
        if let words = detail.card.description, !words.isEmpty {
            if case .you = detail.descriptionBy {
                tracked(
                    Bubble(text: words, bots: bots, wide: wide)
                        .accessibilityFocused($focusedMessage, equals: PreviousMessage.description)
                        .apart(), id: PreviousMessage.description)
            } else {
                let reading = readings.of("asks for", words)
                ForEach(reading.pieces, id: \.self) { parts in
                    VStack(alignment: .leading, spacing: Space.m) {
                        if parts.lowerBound == 0, case .bot(let bot) = detail.descriptionBy {
                            Who(name: inALine(bot), look: seen.looks[bot],
                                time: detail.card.createdAtMs.map(seen.moment.when))
                        }
                        MarkdownPiece(reading: reading, parts: parts, cards: cards).equatable()
                    }
                    .apart(parts == reading.pieces.last)
                }
            }
        }
    }

    /// What a bot wrote in it, read.
    private func reading(_ line: ChatLine, _ seen: Seen) -> Reading? {
        switch line {
        case .bots(let message, _): return readings.of(line.id, message.text, most: Self.longest)
        case .writing(let id):
            let reply = chat.replies.first { $0.id == id }
            return reply.map {
                readings.of(id, $0.text, isWriting: goesOn($0) && !seen.isAway)
            }
        default: return nil
        }
    }

    /// One view for each row, so that a long chat isn't built whole to count
    /// them.
    private func view(
        _ row: ChatRow, _ lines: [ChatLine], _ messages: [MessageInfo], _ seen: Seen
    ) -> some View {
        tracked(
            VStack(alignment: .leading, spacing: Space.xxl) {
                if let reading = row.reading {
                    piece(row, of: reading, messages, seen)
                } else {
                    view(row.line, lines, seen)
                }
            }
            .apart(row.isLast), id: row.id)
    }

    private func tracked(_ content: some View, id: String) -> some View {
        content
            .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: {
                scroll.measures(id, frame: $0)
                finishLanding(id)
            }
            .onDisappear { scroll.measures(id, frame: nil) }
            .id(id)
    }

    private func finishLanding(_ id: String) {
        guard landing == id, hasReadableRoom else { return }
        guard scroll.isAtStart(of: id) else { scroll.alignMessage(id); return }
        // Focus may itself ask the system to reveal a slightly different
        // part of the row. Keep its measured start until a deliberate scroll
        // or another navigation action, but move accessibility focus once.
        if previous.destination == id {
            previous.lands(on: id)
            focusedMessage = id
        }
    }

    /// Some of what a bot wrote: over the first who it is, under the last how
    /// it ended.
    private func piece(
        _ row: ChatRow, of reading: Reading, _ messages: [MessageInfo], _ seen: Seen
    ) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            if row.isFirst {
                VStack(alignment: .leading, spacing: Space.m) { head(row.line, messages, seen) }
                    .padding(.bottom, Space.m)
            }
            MarkdownPiece(reading: reading, parts: reading.pieces[row.piece], cards: cards)
                .equatable()
            if row.isLast { foot(row.line, reading, seen) }
        }
        .onScrollVisibilityChange(threshold: Self.glimpse) { isSeen in
            if isSeen { wantSteps(of: row.line) }
        }
    }

    @ViewBuilder
    private func view(
        _ line: ChatLine, _ lines: [ChatLine], _ seen: Seen
    ) -> some View {
        switch line {
        // Those are a bot's words, in pieces.
        case .writing, .bots: EmptyView()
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
                    .accessibilityFocused($focusedMessage, equals: message.id)
                if let note = chat.notes[message.id], runs.contains(where: \.isActive) {
                    ForgeLine(words: flowing(note))
                        .fixedSize(horizontal: false, vertical: true)
                        .multilineTextAlignment(.trailing)
                }
            }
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

    /// Who wrote it and when, and what it did before.
    @ViewBuilder
    private func head(_ line: ChatLine, _ messages: [MessageInfo], _ seen: Seen) -> some View {
        if case .bots(let message, let earlier) = line {
            Who(
                name: inALine(message.author), look: seen.looks[message.author],
                time: seen.moment.when(message.tsMs))
            fold(
                store.steps(of: message, among: messages), earlier, id: message.replyId
            ) { store.steps(of: $0, among: messages) }
        } else if let reply = reply(in: line) {
            Who(
                name: inALine(reply.bot), look: seen.looks[reply.bot],
                time: run(of: reply).map { seen.moment.when($0.createdAtMs) },
                // Nobody knows how a run stands that isn't listed yet.
                isWriting: run(of: reply).map { $0.standing == .working } ?? true)
            fold(store.steps(of: reply, among: messages), [], id: reply.id) { _ in [] }
        }
    }

    /// The way to the rest of a message that's cut, and how a reply ended
    /// that was never finished.
    @ViewBuilder
    private func foot(_ line: ChatLine, _ reading: Reading, _ seen: Seen) -> some View {
        if case .bots(let message, _) = line, let count = reading.cutFrom {
            Button {
                whereabouts.push(.message(talk, message.id))
            } label: {
                ShowAll(words: "Show all \(count.formatted(.number.locale(Forges.english))) characters")
            }
            .buttonStyle(.plain)
        } else if let reply = reply(in: line), let run = run(of: reply), run.endedShort {
            ForgeLine(
                standing: run.standing,
                words: run.ending(stoppedHere: chat.stopped[run.id], seen.moment)
            )
            .padding(.top, Space.m)
        }
    }

    private func reply(in line: ChatLine) -> Reply? {
        guard case .writing(let id) = line else { return nil }
        return chat.replies.first { $0.id == id }
    }

    private func run(of reply: Reply) -> RunSummary? {
        runs.first { $0.id == reply.runId }
    }

    /// Nobody knows how a run goes on that isn't listed yet.
    private func goesOn(_ reply: Reply) -> Bool {
        run(of: reply)?.isActive ?? true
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

    private func wantSteps(of line: ChatLine) {
        if let reply = reply(in: line) { store.want(.run(reply.run)) }
        guard case .bots(let message, _) = line, let id = message.runId,
            let run = store.runs.value?.first(where: { $0.id == id })
        else { return }
        store.want(.run(run.number))
    }

    /// `isSaid` is whether a notice over it says already that it asks you.
    private func live(
        _ run: RunSummary, isNamed: Bool, isSaid: Bool, _ seen: Seen
    ) -> some View {
        LiveLine(
            standing: isSaid ? nil : run.standing,
            time: isSaid ? nil : seen.lasted(since: run.createdAtMs),
            bot: inALine(run.bot), look: seen.looks[run.bot], isNamed: isNamed,
            canStop: store.isConnected
        ) {
            notStopped = await store.stop(run)
        }
    }

    // MARK: The prompt

    private var writer: Writer? {
        switch talk {
        case .lead: Writer(store, talk: talk, place: .factorysChat)
        case .project: Writer(store, talk: talk, place: .project)
        case .card: Writer(store, talk: talk, place: .card(state, bot: ownBot))
        case .bot: nil
        }
    }

    /// The card's own.
    private var ownBot: String? {
        guard case .bot(let bot)? = card?.card.assignee else { return nil }
        return bot
    }

    /// Whether its bot is done with it, and it's yours to look at.
    private var state: Writing.Card {
        guard let card = card?.card else { return .open }
        if case .done(let done)? = asksIfDone?.ask { return done.didntComeIn ? .missed : .finished }
        let runs = card.run.map { [.known(.queued), .known(.running), .known(.waiting)].contains($0.status) }
        let isPast = [.known(.review), .known(.done)].contains(card.shownIn.actsAs)
        return runs != true && isPast ? .finished : .open
    }

    private var hint: Hint? {
        let general = Hint(store.leader, bots: store.bots.value)
        guard case .card = talk, !isGone else {
            return switch talk {
            case .bot: nil
            case .project(let name): general.map { _ in .project(inALine(name)) }
            case .lead, .card: general
            }
        }
        guard let card = card?.card, let bot = ownBot else { return general }
        switch state {
        case .finished: return .missing
        case .missed: return .whatToDo
        case .open: return (card.waitsFor ?? []).isEmpty ? .bot(inALine(bot)) : .note
        }
    }
}

/// Forge's words are English, whatever language the phone is in.
enum Forges {
    static let english = Locale(identifier: "en_US")
}

extension View {
    /// The room between two things in a chat, under the one before.
    fileprivate func apart(_ isApart: Bool = true) -> some View {
        padding(.bottom, isApart ? Space.xxl : 0)
    }
}

extension Array {
    /// The last of them that are all so.
    fileprivate func suffix(while isSo: (Element) -> Bool) -> ArraySlice<Element> {
        self[(lastIndex { !isSo($0) }.map { $0 + 1 } ?? startIndex)...]
    }
}

extension ChatLine {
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
    /// The cards that start once this one is done.
    func next(after card: CardInfo) -> [Int] {
        let cards = card.project.flatMap { store[board: $0].value?.cards } ?? []
        return cards.filter { ($0.waitsFor ?? []).contains(card.number) }.map(\.number).sorted()
    }
}

/// A card's number opens the card. An address was asked about by then. It's
/// a view of its own because every link of the chat is made anew with it.
private struct OpensCards: ViewModifier {
    let talk: Talk
    @Environment(Whereabouts.self) private var whereabouts

    func body(content: Content) -> some View {
        content.environment(
            \.openURL,
            OpenURLAction { url in
                guard let number = Ink.card(of: url) else { return .systemAction }
                if talk != .card(number) { whereabouts.push(.card(number)) }
                return .handled
            })
    }
}

/// Back to the newest line.
private struct NewestButton: View {
    let act: () -> Void

    var body: some View {
        Button(action: act) {
            Symbol.newest.drawn(Fixed.discSymbol)
                .foregroundStyle(Paint.text)
                .frame(width: Space.tap, height: Space.tap)
                .contentShape(.circle)
        }
        .buttonStyle(.plain)
        .glassEffect(.regular.interactive(), in: .circle)
        .accessibilityLabel("To the newest message")
    }
}
