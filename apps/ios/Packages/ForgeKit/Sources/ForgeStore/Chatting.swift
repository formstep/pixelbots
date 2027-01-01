import ForgeLink
import ForgeText
import ForgeWire
import Foundation

/// What the factory's store reads and sends for its chats
/// (docs/spec-ios.md §5.3, §5.4, §10.2).
extension FactoryStore {
    static let page = 50

    /// The chat of `talk`, the same each time.
    public func chat(_ talk: Talk) -> ChatStore {
        if let chat = chats[talk] { return chat }
        let chat = ChatStore(talk, outbox: outbox)
        chats[talk] = chat
        return chat
    }

    /// The runs of a chat, the newest first.
    public func runs(in talk: Talk) -> [RunSummary] {
        let leader = leader
        return (runs.value ?? []).filter { Talk(place: $0.channel, leader) == talk }
    }

    /// Old project/card messages are still owned by their original chat.
    /// Chat shows these outboxes without moving or silently retargeting them.
    public var retainedChats: [ChatStore] {
        chats.values.filter { chat in
            switch chat.talk {
            case .card, .project: !chat.outgoing.isEmpty
            default: false
            }
        }.sorted { $0.talk.source < $1.talk.source }
    }

    // MARK: Reading

    func loadChat(_ talk: Talk, as need: Need? = nil) async {
        let chat = chat(talk)
        do {
            let newest = try await messages(in: talk)
            chat.take(newest: newest.read, limit: newest.limit)
            // The newest page may not reach an old notice already being
            // read. Its ask can have ended without posting another message.
            try await refreshNotices(in: chat, before: newest.read.first?.seq)
            chat.problem = nil
            chat.forget(runs.value ?? [])
            wasRead(need ?? .chat(talk))
        } catch {
            chat.problem = Self.words(for: error) ?? chat.problem
        }
    }

    /// Refresh only pages containing retained, unresolved notices. Settled
    /// resolutions are immutable. Never read resolution from event data or
    /// drop the reader's older history to refresh a notice.
    private func refreshNotices(in chat: ChatStore, before first: Int?) async throws {
        guard let first else { return }
        var pending = chat.messages.filter { $0.seq < first && $0.approval != nil && $0.ended == nil }
        while let newest = pending.last {
            let page = try await messages(in: chat.talk, before: newest.seq + 1)
            chat.refreshNotices(from: page.read)
            let covered = Set(page.read.map(\.id))
            pending.removeAll { covered.contains($0.id) || $0.id == newest.id }
        }
    }

    /// Reads one older page. Whoever asks while one is read waits for that
    /// one. If it was given up they read it themselves. It comes into the chat
    /// `once` that's back.
    @discardableResult
    public func readOlder(
        in talk: Talk, quietly: Bool = false, once isReady: @escaping () async -> Void
    ) async -> OlderPage {
        let chat = chat(talk)
        while let reading = chat.readingOlder {
            let page = await reading.value
            guard page == .cancelled, !Task.isCancelled else { return page }
        }
        guard chat.hasOlder, let before = chat.messages.first?.seq else { return .ended }
        let reading = Task {
            defer { chat.readingOlder = nil }
            return await older(than: before, in: chat, once: isReady)
        }
        chat.readingOlder = reading
        let page = await withTaskCancellationHandler {
            await reading.value
        } onCancel: {
            reading.cancel()
        }
        if !quietly, case .failed(let words) = page { chat.problem = words }
        return page
    }

    /// A page of a chat, or as much of one as fits in an answer.
    private func messages(
        in talk: Talk, before: Int? = nil
    ) async throws -> Fitted<[MessageInfo]> {
        try await fitting(Self.page) { [id, link, source = talk.source] limit in
            try await link.call(
                .channelHistory,
                HistoryParams(factory: id, channel: source, before: before, limit: limit))
        }
    }

    private func older(
        than before: Int, in chat: ChatStore, once isReady: () async -> Void
    ) async -> OlderPage {
        do {
            try Task.checkCancellation()
            let older = try await messages(in: chat.talk, before: before)
            await isReady()
            try Task.checkCancellation()
            // A refreshed newest page may have replaced this boundary while
            // the request was away. Never introduce a history gap.
            guard chat.messages.first?.seq == before else { return .cancelled }
            let added = older.read.filter { $0.seq < before }
            guard older.read.isEmpty || added.count == older.read.count else {
                throw LinkError.unreadable
            }
            chat.take(older: added, limit: older.limit)
            return .read(added.count)
        } catch {
            guard !Task.isCancelled, let words = Self.words(for: error) else { return .cancelled }
            return .failed(words)
        }
    }

    /// A piece of a reply came.
    func take(_ delta: RunDelta) {
        let chat = chat(Talk(place: delta.channel, leader))
        if chat.take(delta), isWanted(.run(delta.run)) {
            changed(.run(delta.run), isShown: true)
        }
    }

    /// The runs were read again: what those that ended were writing is a
    /// message now, or it never will be.
    func runsWereRead() {
        for chat in chats.values {
            let ended = (runs.value ?? []).filter { run in
                !run.isActive && chat.replies.contains { $0.runId == run.id }
            }
            guard !ended.isEmpty else { continue }
            chat.ending.formUnion(ended.map(\.id))
            ask(front.contains(.history(chat.talk)) ? .history(chat.talk) : .chat(chat.talk))
        }
    }

    // MARK: Sending

    /// What sending `text` would start. None when the Mac doesn't say.
    public func preview(_ text: String, to talk: Talk) async -> PostPreview? {
        guard isConnected, let place = talk.place else { return nil }
        return try? await link.call(
            .channelPreview, PostParams(factory: id, channel: place, text: text))
    }

    /// Puts a message in its chat and sends it once those before it have an
    /// answer. One of a page that's refused goes back to that page.
    public func send(_ text: String, to talk: Talk, fromPage: Bool = false) async -> Sent {
        let chat = chat(talk)
        let message = Outgoing(id: UUID(), text: text, state: isConnected ? .going : .held)
        guard chat.writes(message) else {
            if fromPage { chat.delete(message.id) }
            return .refused(ChatStore.notKept)
        }
        guard isConnected else { return .held }
        let sent = await deliver(message, in: chat)
        if fromPage, case .refused = sent { chat.delete(message.id) }
        return sent
    }

    /// Whether all you can do with one is delete it.
    public func isTooOld(_ message: Outgoing) -> Bool { message.isTooOld(at: now) }

    /// You asked for one that stayed to be sent.
    public func sendAgain(_ id: Outgoing.ID, in talk: Talk) async -> Sent {
        let chat = chat(talk)
        guard let message = chat.outgoing.first(where: { $0.id == id }) else { return .held }
        guard isConnected, message.state != .going, !message.isTooOld(at: now) else {
            return message.resting == .held ? .held : .unconfirmed
        }
        chat.change(id, to: .going)
        return await deliver(message, in: chat)
    }

    /// The Mac is reached again: what was held in the chat on screen goes,
    /// if the factory `isShown`. The rest stays, since a message starts a
    /// bot, and one that goes hours later, unseen, would surprise. One
    /// without an answer goes again from any chat, soon after its first try:
    /// the Mac does it once. All in the order they were written.
    func sendWaiting(isShown: Bool) {
        for chat in chats.values {
            let isOnScreen = isShown && front.contains(.chat(chat.talk))
            // A paired phone has only the lead's conversation now. Older
            // destinations are recovered there, but only an explicit retry
            // may send them. Reading their work is not opening their outbox.
            guard isHere || chat.talk == .lead || isOnScreen else { continue }
            for message in chat.outgoing {
                let goes = switch message.state {
                case .held: isOnScreen
                case .unconfirmed: link.writesOnce && message.isRecent(at: now)
                case .going, .refused: false
                }
                guard goes else { continue }
                chat.change(message.id, to: .going)
                _ = queued(message, in: chat)
            }
        }
    }

    private func deliver(_ message: Outgoing, in chat: ChatStore) async -> Sent {
        await queued(message, in: chat).value
    }

    private func queued(_ message: Outgoing, in chat: ChatStore) -> Task<Sent, Never> {
        let before = chat.sending
        let task = Task {
            _ = await before?.value
            return await post(message, in: chat)
        }
        chat.sending = task
        return task
    }

    private func post(_ message: Outgoing, in chat: ChatStore) async -> Sent {
        // Only a bot's old chat has none, and it has no prompt.
        guard let place = chat.talk.place else { return .held }
        // It waited for the one before it, and meanwhile the Mac may have
        // gone, or you left the app.
        guard isConnected else { return chat.rests(message.id) }
        // As it is by now: you may have asked for it again since.
        guard let (request, isFirst) = chat.sends(message.id, at: now) else {
            return .refused(ChatStore.notKept)
        }
        let params = PostParams(
            factory: id, channel: place, text: message.text, requestId: request)
        do {
            let result: PostResult = try await writes.during {
                try await link.call(.channelPost, params)
            }
            chat.arrived(message.id)
            // One that names a card may go to that card.
            let went = Talk(place: result.message.channel, leader)
            chats[went]?.take(posted: result.message, note: result.note)
            return .posted(result)
        } catch LinkError.refused(let refusal) {
            // The Mac doesn't know how it ended. Once you've looked, it's
            // another message.
            if refusal.code == RpcError.conflict { chat.renew(message.id) }
            chat.change(message.id, to: .refused(refusal.message))
            return .refused(refusal.message)
        } catch LinkError.tooLong {
            if isFirst { chat.neverSent(message.id) }
            chat.change(message.id, to: .refused(Self.tooLong))
            return .refused(Self.tooLong)
        } catch LinkError.notConnected {
            // This try wasn't sent. One before it may have been.
            if isFirst { chat.neverSent(message.id) }
            return chat.rests(message.id)
        } catch {
            // It may be there. Sent again by itself, it could be there twice.
            chat.change(message.id, to: .unconfirmed)
            return .unconfirmed
        }
    }

    // MARK: Stopping

    /// Stops a run. Gives the Mac's words if it didn't. Without an answer it
    /// may have, so the next tap asks the same again and not a second thing.
    public func stop(_ run: RunSummary) async -> String? {
        guard isConnected else { return nil }
        let request = stopping[run.id] ?? UUID()
        stopping[run.id] = request
        do {
            let params = RunParams(factory: id, run: run.number, requestId: request)
            let stopped: RunSummary = try await writes.during {
                try await link.call(.runCancel, params)
            }
            guard stopped.number == run.number, stopped.id == run.id else {
                throw LinkError.unreadable
            }
            stopping[run.id] = nil
            chat(Talk(place: run.channel, leader)).stopped[run.id] = now
            return nil
        } catch {
            if case LinkError.refused = error { stopping[run.id] = nil }
            return Self.words(for: error)
        }
    }

    // MARK: Steps

    /// What a run did, once it's read.
    public func steps(of run: Int) -> [StepInfo]? {
        self[run: run].value?.steps
    }

    /// What a bot did between the message it wrote before and this one, as
    /// far as that's known: with a message between them that isn't here, it
    /// isn't.
    public func steps(of message: MessageInfo, among messages: [MessageInfo]) -> [Step] {
        guard let run = runs.value?.first(where: { $0.id == message.runId }),
            let steps = steps(of: run.number)
        else { return [] }
        let its = messages.filter { $0.runId == message.runId && $0.authorKind == .known(.bot) }
        let before = its.last { $0.seq < message.seq }
        guard before != nil || (message.reply ?? 0) == 0 else { return [] }
        return steps.done(after: before?.tsMs ?? 0, until: message.tsMs)
    }

    /// What it did since its last message, while it writes the next.
    public func steps(of reply: Reply, among messages: [MessageInfo]) -> [Step] {
        let before = messages.last { $0.runId == reply.runId && $0.authorKind == .known(.bot) }
        guard before != nil || reply.number == 0 else { return [] }
        return (steps(of: reply.run) ?? []).done(after: before?.tsMs ?? 0, until: .max)
    }
}

extension [StepInfo] {
    fileprivate func done(after: Int, until: Int) -> [Step] {
        filter { step in
            step.kind == .known(.toolCall)
                && step.finishedAtMs.map { $0 > after && $0 <= until } ?? false
        }.map {
            Step(tool: $0.tool ?? "", summary: $0.summary ?? "", isFailed: $0.status == .known(.failed))
        }
    }
}
