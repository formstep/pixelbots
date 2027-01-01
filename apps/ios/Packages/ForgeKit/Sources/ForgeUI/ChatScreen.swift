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
    @State private var room = ChatRoom()
    @AccessibilityFocusState private var focusedMessage: String?
    @State private var isWriting = false
    @State private var readings = Readings()
    @State private var catalog = MessageCatalog()
    /// What the Mac said of a stop it didn't do.
    @State private var notStopped: String?
    @State private var revisionProblem: String?

    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.measures) private var measures
    @Environment(\.isDesk) private var isDesk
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
        .alert("Can’t start a new instruction", isPresented: Binding(
            get: { revisionProblem != nil }, set: { if !$0 { revisionProblem = nil } }
        )) { Button("OK", role: .cancel) {} } message: {
            Text(verbatim: revisionProblem ?? "")
        }
        .modifier(KeptUp(store: store, needs: needs))
        .onChange(of: news, initial: true) { store.opened(talk) }
        .task(id: isLaidOut ? whereabouts.messageOpening : nil) {
            guard isLaidOut, let opening = whereabouts.messageOpening, opening.talk == talk else { return }
            whereabouts.messageOpening = nil
            scroll.browse()
            previous.find(message: opening.id, in: store, talk: talk, showing: reveal, once: scroll.awaitsOlder)
        }
    }

    // MARK: What it's made of

    private var chat: ChatStore { store.chat(talk) }

    private var card: CardDetail? {
        if case .card(let number) = talk { store[card: number].value } else { nil }
    }

    private var needs: Set<Need> {
        if case .project = talk, isGone { return [.bots, .projects] }
        var needs: Set<Need> = [.bots, .projects, .runs, .asks, .boards, .chat(talk)]
        if talk == .lead {
            needs.formUnion(Need.ofAsks(in: store))
            needs.insert(.results)
            for project in store.projects.value ?? [] {
                needs.insert(.board(project: project.name))
                if isDesk, store.isHere { needs.insert(.files(project: project.name)) }
            }
            if isDesk, store.isHere { needs.insert(.documents) }
        }
        if case .card(let number) = talk { needs.insert(.card(number)) }
        // Which card starts after it.
        if let project = card?.card.project { needs.insert(.board(project: project)) }
        return needs
    }

    /// Grows with what comes while it's open, which is read then.
    private var news: Int { chat.messages.last?.seq ?? 0 }

    /// Whether all it opens with is here: what's said, and what a card asks
    /// for over it.
    private var isRead: Bool {
        guard chat.isSettled, case .card(let number) = talk else { return chat.isSettled }
        return store[card: number].value != nil || store[card: number].problem != nil
    }

    /// Whether its rows are the ones that stay: a card's are folded once its
    /// runs are known, and a message looked for before would be gone by then.
    private var isLaidOut: Bool {
        guard isRead, case .card = talk else { return isRead }
        return store.runs.value != nil || store.runs.problem != nil
    }

    /// The Mac has no such card, and says so, or no such project.
    private var isGone: Bool {
        if case .project(let name) = talk { return store.projects.value != nil && store.project(name) == nil }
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

    private var hasRetainedMessages: Bool {
        !isDesk && talk == .lead && !store.retainedChats.isEmpty
    }

    /// Nothing stands over what's new, so it begins at the top.
    private var isShort: Bool {
        chat.messages.isEmpty && chat.outgoing.isEmpty && chat.replies.isEmpty && !hasRetainedMessages
    }

    /// Whether nobody but Forge has said anything to a new factory's lead:
    /// what Forge asks then stands under what the lead is for.
    private var isNew: Bool {
        talk == .lead && chat.outgoing.isEmpty && chat.replies.isEmpty && !chat.hasOlder && !hasRetainedMessages
            && chat.messages.allSatisfy { $0.authorKind == .known(.forge) }
    }

    /// The chat opens at its newest line. A card nothing has worked on yet
    /// opens at what it asks for.
    private var startsAtTop: Bool {
        guard let card = card?.card else { return isShort || isNew || isGone }
        return card.run == nil && runs.isEmpty
    }

    private var bots: Set<String> { Set((store.bots.value ?? []).map(\.id)) }

    private var cards: Set<Int> { store.linkedCards(in: talk) }

    /// History names a message; the chat lays out its reply, or the last
    /// reply whose fold holds it. Reveal that fold before the measured jump.
    private func reveal(_ message: MessageInfo) -> String {
        let lines = chatLines(
            chat.words, runs: runs, waiting: Set((store.asks.value ?? []).map(\.id)),
            foldsRuns: card != nil, at: Moment(session.clock.now(), calendar: session.clock.calendar))
        let landing = ReplyLanding(message: message, lines: lines)
        if landing.opensFold { opened.insert(landing.row) }
        return landing.row
    }

    private func findPrevious() {
        // A second tap may arrive before SwiftUI has measured the target.
        // Retry that request without replacing its jump with a search.
        if previous.isBusy { return previous.goes(in: scroll, isReadable: true) }
        scroll.browse()
        previous.find(in: store, talk: talk, once: scroll.awaitsOlder)
    }

    private func toNewest() {
        previous.cancel()
        scroll.toEnd()
    }

    private func toTop() {
        previous.cancel()
        scroll.toTop(isStill: isStill)
    }

    // MARK: The screen

    private func screen(_ seen: Seen) -> some View {
        // A geometry callback runs on every scroll tick. Resolve the card,
        // its runs and whether this chat is new only when the view updates.
        let startsAtTop = self.startsAtTop
        let isPinned = !size.isAccessibilitySize
        let isReadable = room.isReadable(measures)
        let showsNewest = scroll.showsNewest
        return ScrollView {
            // Each thing has the room to the next under it, as the pieces of
            // a long message have none between them.
            LazyVStack(alignment: .leading, spacing: 0) {
                // Each row has the margin itself. With one around them all, a
                // short chat that changed height went to the screen's edge:
                // SwiftUI puts the row it holds at the leading edge.
                Group {
                    if !isPinned, let card, !isGone { cardHead(card, seen).apart() }
                    content(seen)
                }
                .padding(.horizontal, Space.margin)
            }
            .scrollTargetLayout()
            .padding(.top, Space.s)
            .shown(isReadable)
        }
        // A new one for what's read, which then opens at its end. In the one
        // that showed that it loads, a card's long text got a guessed height,
        // and SwiftUI looked for the end where nothing was (card #251).
        .id(isRead)
        // Insets have already reduced the proposed view size here; taking
        // them off again would hide readable chats on smaller phones.
        .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: {
            room.viewport = $0.height
            scroll.viewport($0)
        }
        // The end is held only for whoever follows. SwiftUI lets go of it by
        // itself for a finger, but not for a scroll without one.
        .defaultScrollAnchor(startsAtTop || !scroll.follows ? .top : .bottom)
        // One that fits starts under the bar, with the room at its foot.
        .defaultScrollAnchor(.top, for: .alignment)
        // The phone's eager newest page changes height as a reply streams.
        // A bottom size-change anchor compensates for that growth a second
        // time after ChatScroll has found the end, leaving an empty viewport.
        // Keep its measured top; ChatScroll alone follows the growing end.
        .defaultScrollAnchor(isDesk && !startsAtTop && scroll.follows ? .bottom : .top, for: .sizeChanges)
        .scrollPosition($scroll.position)
        .scrollDismissesKeyboard(.immediately)
        // A phone has the system's soft blur where they pass under the bar and
        // the prompt. The Mac app ends them in the canvas.
        .scrollEdgeEffectHidden(isDesk, for: [.top, .bottom])
        .scrollEdgeEffectStyle(.soft, for: [.top, .bottom])
        // All of it in one: while a long chat opens SwiftUI drops some of
        // several changes in a frame, and a value of its own that then stays
        // the same is never told again.
        .onScrollGeometryChange(for: ScrollGeometry.self) { $0 } action: {
            scroll.stands($1, startsAtTop: startsAtTop)
        }
        .onScrollPhaseChange { _, phase, context in
            scroll.moves(phase, in: context.geometry, startsAtTop: startsAtTop)
        }
        .modifier(ChatBrowsing(
            store: store, talk: talk, scroll: scroll, previous: previous, isReadable: isReadable,
            focus: $focusedMessage))
        .modifier(ChatEdges(
            scroll: scroll, previous: previous, showsNewest: showsNewest, isReadable: isReadable,
            head: $room.head, toNewest: toNewest
        ) {
            ChatChrome(room: room.screen, candidate: $room.chrome) {
                top(seen, isPinned: isPinned, isReadable: isReadable)
            }
        })
        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { room.screen = $0 }
        .docked(
            hint, writer, under: room.head, fades: !showsNewest, isWriting: $isWriting)
        .environment(\.questionContext, talk == .lead ? QuestionContext(store: store, seen: seen) : nil)
        .background(Paint.canvas)
        .chatBar(isDesk || isGone ? nil : who(seen), isLead: talk == .lead)
        .watchesAnswers(of: store)
        .modifier(OpensCards())
        .environment(\.messageNames, store.messageNames(includingFiles: isDesk, catalog: catalog))
        .environment(\.isMacAway, seen.isAway)
        .animation(isStill ? nil : Motion.fade, value: session.reach == nil)
        .onChange(of: chat.outgoing.last?.id) { old, new in
            // What you just wrote is what you want to see.
            if new != nil, new != old { toNewest() }
        }
    }

    @ViewBuilder
    private func top(_ seen: Seen, isPinned: Bool, isReadable: Bool) -> some View {
        // The Mac app says it once, in the page's head.
        let reach = isDesk ? nil : session.reach
        let problem = isGone ? nil : problem
        // It goes while you write, as the tabs do.
        let card = isPinned && !isWriting && !isGone ? card : nil
        VStack(alignment: .leading, spacing: 0) {
            if reach != nil || problem != nil || card != nil {
                VStack(alignment: .leading, spacing: 0) {
                    if let reach { ChatReach(reach: reach, calendar: session.clock.calendar) }
                    if let problem {
                        FailureLine(words: problem) {
                            notStopped = nil
                            session.retry(needs)
                        }
                    }
                    if let card {
                        Button(action: toTop) { cardHead(card, seen) }
                            .buttonStyle(.plain)
                            .hovered(taller: 0)
                    }
                }
                .pinned()
            }
            if previous.hasLane {
                let canFind = previous.canFind(in: chat, isConnected: store.isConnected)
                PreviousLane(
                    state: previous.state,
                    showsButton: isReadable && scroll.showsPrevious && (canFind || chat.hasOlder),
                    canFind: canFind, isAway: session.reach != nil, find: findPrevious)
            }
        }
        .padding(.horizontal, Space.margin)
    }

    private func who(_ seen: Seen) -> ChatWho {
        ChatWho(talk, store, seen, card: card?.card)
    }

    private func cardHead(_ detail: CardDetail, _ seen: Seen) -> some View {
        CardHead(
            card: detail.card, then: seen.next(after: detail.card), looks: seen.looks,
            warning: detail.titleWarning)
    }

    // MARK: Its lines

    @ViewBuilder
    private func content(_ seen: Seen) -> some View {
        if isGone, case .card(let number) = talk {
            EmptyLine("Card #\(String(number)) isn't there any more.").apart()
        } else if isGone, case .project(let name) = talk {
            EmptyLine("\(inALine(name)) isn't there any more.").apart()
        } else if !isRead {
            if session.reach == nil { Skeleton(hasLead: false).apart() }
        } else {
            let messages = chat.messages
            let results = ChatResults(
                results: talk == .lead ? store.shelf.results.value ?? [] : [],
                done: Set(store.referenceCards.filter(\.isDone).map(\.number)), messages: messages,
                notBefore: chat.hasOlder ? messages.first?.tsMs ?? .min : .min)
            let lines = chatLines(
                chat.words.showing(results), runs: runs, waiting: Set((store.asks.value ?? []).map(\.id)),
                foldsRuns: card != nil, at: seen.moment)
            let decisions = ChatDecisions(
                messages: talk == .lead ? messages : [], lines: lines,
                local: talk == .lead ? whereabouts.questions(in: store).receipts : [], results: results)
            receiptLines(after: nil, decisions)
            if let card, let words = card.asksFor {
                let isParted = !lines.isEmpty || !chat.outgoing.isEmpty || asksIfDone != nil
                asksFor(words, of: card, isParted: isParted, seen)
            }
            let rows = ChatRow.all(lines) { reading($0, seen) }
            let recent = rows.firstIndex { $0.id == scroll.opensWith } ?? rows.opening
            // The day over it goes with it.
            let from = recent > 0 && rows[recent - 1].line.isDay ? recent - 1 : recent
            if isShort || isNew, card?.asksFor == nil { nothing(seen).apart() }
            let pages = ChatPage.all(rows[..<from], starts: scroll.starts) + [
                ChatPage(rows: rows[from...], id: .newest, isNewest: true)
            ]
            let order = ChatOrder(pages, description: descriptionRows, isYours: descriptionIsYours)
            ChatHistory(pages: pages, measures: { scroll.measures($0, frame: $1) }) { row in
                view(row, lines, messages, seen, results, decisions)
            } newest: {
                // The last ones, as many as fill the screen, are laid out
                // whole. Older groups stay lazy and bounded.
                newest(Array(rows[from...])) { row in
                    view(row, lines, messages, seen, results, decisions)
                } asks: {
                    if let ask = asksIfDone, !lines.contains(where: { $0.isNotice(of: ask.id) }) {
                        AskInChat(id: ask.id, what: ask.notice(store.leader), store: store, seen: seen).apart()
                    }
                }
            }
            .onChange(of: order, initial: true) {
                scroll.laysOut($1)
                previous.laysOut($1)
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
            let id = message.id.uuidString
            OutgoingView(
                message: message, reading: cut(id, ModelRequest.pending(message.text)?.words ?? message.text),
                bots: bots,
                isConnected: store.isConnected, isTooOld: store.isTooOld(message)
            ) {
                whereabouts.push(.message(talk, id))
            } send: {
                Task { _ = await store.sendAgain(message.id, in: talk) }
            } delete: {
                chat.delete(message.id)
            }
            .apart()
        }
        if !isDesk, talk == .lead {
            ForEach(store.retainedChats, id: \.talk) { retained in
                PhoneRetainedOutbox(store: store, chat: retained, bots: bots).apart()
            }
        }
        ForEach(atEnd, content: view)
    }

    @ViewBuilder
    private func nothing(_ seen: Seen) -> some View {
        if talk == .lead, let lead = store.lead {
            BotHead(
                bot: lead, look: seen.looks[lead.id], works: store.works(lead),
                words: "Say what you want, and it proposes the work and the bots for it.")
        } else {
            EmptyLine("Nothing here yet.")
        }
    }

    private var descriptionIsYours: Bool {
        if case .you = card?.descriptionBy { true } else { false }
    }

    /// The rows of what the card asks for, as `asksFor` tracks them.
    private var descriptionRows: [String] {
        guard let words = card?.asksFor else { return [] }
        return cut("asks for", words).pieces.indices.map(PreviousMessage.description(piece:))
    }

    private func asksFor(
        _ words: String, of detail: CardDetail, isParted: Bool, _ seen: Seen
    ) -> some View {
        let reading = cut("asks for", words)
        // The pieces of a text are its places in it: none ever moves.
        return ForEach(reading.pieces.indices, id: \.self) { piece in
            tracked(
                CardTextPiece(
                    reading: reading, piece: piece, written: detail.written, looks: seen.looks,
                    bots: bots, cards: cards, isParted: isParted, focus: $focusedMessage
                ) {
                    whereabouts.push(.asked(card: detail.card.number))
                },
                id: PreviousMessage.description(piece: piece))
        }
    }

    /// A text as far as a chat shows it.
    private func cut(_ id: String, _ text: String) -> Reading {
        readings.of(id, text, most: Self.longest)
    }

    /// What a bot or you wrote in it, read.
    private func reading(_ line: ChatLine, _ seen: Seen) -> Reading? {
        switch line {
        case .bots(let message, _): return cut(line.id, message.text)
        case .yours(let message): return cut(line.id, ModelReceipt(message)?.request ?? message.text)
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
        _ row: ChatRow, _ lines: [ChatLine], _ messages: [MessageInfo], _ seen: Seen,
        _ results: ChatResults, _ decisions: ChatDecisions
    ) -> some View {
        tracked(
            VStack(alignment: .leading, spacing: Space.xxl) {
                if let reading = row.reading {
                    if case .yours(let message) = row.line {
                        let receipt = ModelReceipt(message)
                        yours(message, row, of: reading, seen, isModel: receipt != nil)
                        if row.isLast, let receipt { confirmation(receipt, seen) }
                    } else {
                        piece(row, of: reading, messages, seen)
                    }
                } else {
                    if let group = results.groups[row.line.id] {
                        ChatResultGroup(store: store, group: group, moment: seen.moment)
                    } else {
                        view(row.line, lines, seen, decisions)
                    }
                }
                if row.isLast { receiptLines(after: row.line.id, decisions) }
            }
            .apart(row.isLast), id: row.id)
    }

    private func revise(_ revision: ChatRevision) {
        guard talk == .lead, session.shown === store else { return }
        revisionProblem = revision.prepare(in: store, at: whereabouts)
    }

    @ViewBuilder private func receiptLines(after anchor: String?, _ decisions: ChatDecisions) -> some View {
        if let receipts = decisions.receipts[anchor] {
            ForEach(receipts) { item in
                ChatDecision(id: item.id, words: item.words, revise: revise)
            }
        }
    }

    private func tracked(_ content: some View, id: String) -> some View {
        content
            .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: {
                scroll.measures(id, frame: $0)
            }
            .onDisappear { scroll.measures(id, frame: nil) }
            .id(id)
    }

    /// Some of what a bot wrote: over the first who it is, under the last how
    /// it ended.
    private func piece(
        _ row: ChatRow, of reading: Reading, _ messages: [MessageInfo], _ seen: Seen
    ) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            if row.isFirst {
                VStack(alignment: .leading, spacing: Space.m) { head(row.line, messages, seen) }
                    .padding(.top, Space.s)
                    .padding(.bottom, Space.m)
            }
            if isDesk {
                MarkdownPiece(reading: reading, parts: row.parts)
                    .equatable()
                if row.isLast { foot(row.line, reading, seen) }
            } else {
                BotBubbles(reading: reading, parts: row.parts, cards: []) {
                    if row.isLast { foot(row.line, reading, seen) }
                }
                .padding(.bottom, row.isLast ? 0 : Phone.bubbleGap)
            }
        }
        .onScrollVisibilityChange(threshold: Self.glimpse) { isSeen in
            if isSeen { wantSteps(of: row.line) }
        }
    }

    /// An automatic acknowledgment from the saved status, without starting
    /// a run or inserting a second message into history.
    private func confirmation(_ receipt: ModelReceipt, _ seen: Seen) -> some View {
        let lead = store.lead?.id
        let reading = Reading(receipt.answer)
        return VStack(alignment: .leading, spacing: Space.m) {
            Who(name: lead.map(inALine) ?? "Pixelbots", look: lead.flatMap { seen.looks[$0] }, time: "Model settings")
            if isDesk {
                MarkdownPiece(reading: reading, parts: reading.parts.indices)
            } else {
                BotBubbles(reading: reading, parts: reading.parts.indices, cards: []) { EmptyView() }
            }
        }
    }

    /// Your bubble, or some of a high one.
    private func yours(
        _ message: MessageInfo, _ row: ChatRow, of reading: Reading, _ seen: Seen, isModel: Bool
    ) -> some View {
        VStack(alignment: .trailing, spacing: Space.s) {
            Bubble(
                reading: reading, parts: row.parts, bots: bots,
                time: time(message.tsMs, seen),
                revise: !isModel && talk == .lead ? { revise(.message(message.seq, card: reading.singleCard)) } : nil
            ) { whereabouts.push(.message(talk, message.id)) }
            .accessibilityFocused($focusedMessage, equals: row.id)
            if row.isLast {
                HStack(spacing: Space.m) {
                    if talk == .lead, let number = reading.singleCard,
                       store.boards.value?.contains(where: { $0.numbers.contains(number) }) == true {
                        Button { revise(.message(message.seq, card: number)) } label: {
                            Text("Change instruction").type(.footnote)
                                .fixedSize(horizontal: false, vertical: true)
                                .padding(.horizontal, Space.m)
                                .padding(.vertical, Space.s)
                                .background(Paint.panel, in: .rect(cornerRadius: Corner.bubble))
                                .overlay {
                                    RoundedRectangle(cornerRadius: Corner.bubble)
                                        .strokeBorder(Paint.fieldEdge, lineWidth: Space.hair)
                                }
                                .frame(minHeight: Space.tap)
                                .contentShape(.rect)
                        }
                        .buttonStyle(.plain)
                        .foregroundStyle(Paint.markLink)
                        .accessibilityHint("Draft a replacement instruction about card \(number)")
                    }
                    Text(verbatim: seen.moment.clock(message.tsMs))
                        .type(.footnote)
                        .fixedSize()
                        .foregroundStyle(Paint.muted)
                        .accessibilityHidden(true) // The bubble already says when.
                }
            }
            if !isModel, row.isLast, let note = chat.notes[message.id], runs.contains(where: \.isActive) {
                ForgeLine(words: flowing(note))
                    .fixedSize(horizontal: false, vertical: true)
                    .multilineTextAlignment(.trailing)
            }
        }
    }

    @ViewBuilder
    private func view(
        _ line: ChatLine, _ lines: [ChatLine], _ seen: Seen, _ decisions: ChatDecisions
    ) -> some View {
        switch line {
        // Those have a reading, and are drawn from it.
        case .writing, .bots, .yours: EmptyView()
        case .live(let run, let isNamed):
            let ask = askOnCard.flatMap { $0.run == run.number ? $0 : nil }
            if let ask, !lines.contains(where: { $0.isNotice(of: ask.id) }) {
                AskInChat(id: ask.id, what: ask.notice(store.leader), store: store, seen: seen)
            }
            live(run, isNamed: isNamed && ask == nil, isSaid: ask != nil, seen)
        case .day(let day): DayLine(day: day)
        case .forges(let message):
            if talk == .lead, let id = message.decisionID {
                ChatDecision(id: id, words: message.text,
                             question: message.approval?.answers == nil ? nil : decisions.questions[id],
                             time: time(message.tsMs, seen), revise: revise)
            } else {
                ForgeLine(words: flowing(message.text))
            }
        case .asks(_, let id, let what):
            if talk != .lead {
                AskInChat(id: id, what: what, store: store, seen: seen)
            }
        case .ended(let run):
            ForgeLine(
                standing: run.state,
                words: run.ending(stoppedHere: chat.stopped[run.id], seen.moment, isHere: store.isHere)
            )
            // It's the last of what stands over it.
            .padding(.top, Space.m - Space.xxl)
        }
    }

    /// The day stands over the messages. Each bubble keeps its own clock.
    private func time(_ ms: Int, _ seen: Seen) -> String {
        seen.moment.clock(ms)
    }

    /// Who wrote it and when, and what it did before.
    @ViewBuilder
    private func head(_ line: ChatLine, _ messages: [MessageInfo], _ seen: Seen) -> some View {
        if case .bots(let message, let earlier) = line {
            Who(
                name: inALine(message.author), look: seen.looks[message.author],
                time: time(message.tsMs, seen))
            fold(
                store.steps(of: message, among: messages), earlier, id: message.replyId
            ) { store.steps(of: $0, among: messages) }
        } else if let reply = reply(in: line) {
            Who(
                name: inALine(reply.bot), look: seen.looks[reply.bot],
                time: run(of: reply).map { time($0.createdAtMs, seen) },
                // Nobody knows how a run stands that isn't listed yet.
                isWriting: run(of: reply).map { $0.standing == .known(.working) } ?? true)
            fold(store.steps(of: reply, among: messages), [], id: reply.id) { _ in [] }
        }
    }

    /// The way to the rest of a message that's cut, and how a reply ended
    /// that was never finished.
    @ViewBuilder
    private func foot(_ line: ChatLine, _ reading: Reading, _ seen: Seen) -> some View {
        if case .bots(let message, _) = line, let count = reading.cutFrom {
            ShowAllCharacters(count: count) { whereabouts.push(.message(talk, message.id)) }
        } else if let reply = reply(in: line), let run = run(of: reply), run.endedShort {
            ForgeLine(
                standing: run.state,
                words: run.ending(stoppedHere: chat.stopped[run.id], seen.moment, isHere: store.isHere)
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
        // What came of it, and not how: no command, no file that was read.
        let steps: [Step] = []
        if !steps.isEmpty || !earlier.isEmpty {
            Fold(
                steps: steps, earlier: earlier, stepsOfEarlier: { _ in [] }, cards: cards,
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
        let act = { (act: @escaping @MainActor (RunSummary) async -> String?) in
            { @MainActor in notStopped = await act(run) }
        }
        return LiveLine(
            standing: isSaid ? nil : run.state,
            time: isSaid ? nil : seen.lasted(since: run.createdAtMs),
            bot: inALine(run.bot), look: seen.looks[run.bot], isNamed: isNamed,
            canStop: store.isConnected,
            goesOn: run.standing != .known(.canGoOn) ? nil : store.isHere ? .here(act(store.goOn)) : .there,
            stop: act(store.stop))
    }

    // MARK: The prompt

    private var writer: Writer? {
        // Nobody would get it there: the factory's chat does.
        if isGone { return Writer(store) }
        return switch talk {
        case .lead: Writer(store, .chat(talk, .factorysChat))
        case .project: Writer(store, .chat(talk, .project))
        case .card: Writer(store, .chat(talk, .card(state, bot: ownBot)))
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
        card?.card.writing(isAsked: asksIfDone != nil) ?? .open
    }

    private var hint: Hint? {
        let general = Hint(store.leader, bots: store.bots.value)
        if !isDesk, talk == .lead, general != nil, let lead = store.leader.called {
            return .message(inALine(lead))
        }
        guard case .card = talk, !isGone else {
            return switch talk {
            case .bot: nil
            case .project(let name) where !isGone: general.map { _ in .project(inALine(name)) }
            case .lead, .card, .project: general
            }
        }
        if state == .note { return general.map { _ in .note } }
        guard let bot = ownBot else { return general }
        return switch state {
        case .finished: .missing
        case .missed: .whatToDo
        case .open, .note: .bot(inALine(bot))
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
    var isDay: Bool {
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
