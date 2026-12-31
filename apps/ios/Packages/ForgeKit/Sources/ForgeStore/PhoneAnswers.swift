import ForgeLink
import ForgeText
import ForgeWire
import Foundation
import Observation

/// Your answers to a Mac from another device: which can be given, those that
/// are on their way, and what came of them (docs/spec-ios.md §6.8). An answer
/// is never held for later: it would land on something else than what you saw.
///
/// The Mac app beside its forged answers with `FactoryStore.answer` instead,
/// which takes more.
@MainActor @Observable
public final class PhoneAnswers {
    public enum Given: Hashable, Sendable {
        case once, deny
        /// One of a question's, the first being 1.
        case choice(Int)
        case words(String)
    }

    /// How an ask stands here, beside what the Mac says of it.
    public struct Standing: Hashable, Sendable {
        /// The answer that's on its way.
        public internal(set) var going: Given?
        /// Why the last one wasn't taken.
        public internal(set) var problem: String?
        /// Whether it isn't what it was when it came to the screen.
        public internal(set) var hasChanged = false
        /// Whether it takes no answer for a moment, so that a tap meant for
        /// what was there before answers nothing.
        public internal(set) var isResting = false

        public init() {}

        public var takesAnswers: Bool { going == nil && !isResting }
    }

    private struct Key: Hashable {
        let factory: String
        let ask: Int
    }

    /// A mention's answer whose connection ended before its result.
    private struct Unanswered {
        let ask: ApprovalInfo
        let answer: Given
        let request: UUID
        /// When that was first so.
        let since: Int
    }

    private var standings: [Key: Standing] = [:]
    @ObservationIgnored private var unanswered: [Key: Unanswered] = [:]
    /// The Mac's name, and whether it takes signed answers, as its last hello
    /// said.
    private var mac = ""
    private var isTaken = true
    private var isKeyGone = false
    /// How often the Mac took an answer, and how often it or this device
    /// didn't.
    public private(set) var taken = 0
    public private(set) var refused = 0

    @ObservationIgnored private let link: any Link
    @ObservationIgnored private let rest: Duration
    @ObservationIgnored private let writes: Writes

    /// For how long the same request goes again by itself (docs/spec-ios.md
    /// §10.3).
    static let recent = 2 * 60 * 1_000
    nonisolated static let changed = "This ask changed. Read it again."
    static let lost = "Your answer didn't reach your Mac. Answer again."
    static let notSigned =
        "Your answer wasn't signed, so nothing was sent. Try again, or answer on your Mac."
    static let notAccepted =
        "Your Mac didn't accept this phone's answer. Answer on your Mac, or pair this phone again."
    /// forged's own words, by which it says which refusal it is
    /// (docs/spec-relay.md §6.1, §6.2).
    static let macOnly = "this Mac takes that answer on the Mac only"
    static let badSignature = "the answer's signature doesn't match"

    init(_ link: any Link, writes: Writes, rest: Duration = .seconds(2)) {
        (self.link, self.writes, self.rest) = (link, writes, rest)
    }

    public var way: AskPage.Way {
        switch link.answerMeans {
        case .none: .notYet
        case .mentions: .mentions
        case _ where !isTaken: .off(mac: mac)
        case .unsigned: .noKey
        case .keyGone: .keyGone
        case .signed: isKeyGone ? .keyGone : .all
        }
    }

    public func standing(of ask: Int, in factory: FactoryStore) -> Standing {
        standings[Key(factory: factory.id, ask: ask)] ?? Standing()
    }

    func opened(_ hello: Hello) { (mac, isTaken) = (hello.mac, hello.signedAnswers != false) }

    // MARK: What's on the screen

    /// What waits was read again: an ask that's still there may be another
    /// now.
    public func look(at new: [ApprovalInfo], after old: [ApprovalInfo], in factory: FactoryStore) {
        for ask in new {
            guard let before = old.first(where: { $0.id == ask.id }), before != ask else { continue }
            let key = Key(factory: factory.id, ask: ask.id)
            standings[key, default: Standing()].hasChanged = true
            standings[key]?.problem = nil
            letRest(key)
        }
        for ask in old where !new.contains(where: { $0.id == ask.id }) {
            standings[Key(factory: factory.id, ask: ask.id)] = nil
        }
    }

    private func letRest(_ key: Key) {
        standings[key]?.isResting = true
        Task { [weak self, rest] in
            try? await Task.sleep(for: rest)
            self?.standings[key]?.isResting = false
        }
    }

    // MARK: Answering

    /// Gives an answer to an ask as it stands on the screen. One tap gives
    /// one: while it's on its way there's no other.
    public func give(_ answer: Given, to ask: ApprovalInfo, in factory: FactoryStore) async {
        let key = Key(factory: factory.id, ask: ask.id)
        let before = standings[key] ?? Standing()
        guard factory.isConnected, brings(ask), before.takesAnswers, ask.takes(answer), !ask.holdsMore
        else { return }
        var now = before
        (now.going, now.problem) = (answer, nil)
        standings[key] = now
        unanswered[key] = nil
        await carry(answer, to: ask, by: UUID(), in: factory)
    }

    /// Whether the link takes an answer to it at all.
    private func brings(_ ask: ApprovalInfo) -> Bool {
        if way.takesMore { return true }
        return way == .mentions && ask.isMention
    }

    /// `since` is when the same request had no result before.
    private func carry(
        _ answer: Given, to ask: ApprovalInfo, by request: UUID, since: Int? = nil,
        in factory: FactoryStore
    ) async {
        let key = Key(factory: factory.id, ask: ask.id)
        do {
            try await send(answer, to: ask, by: request, in: factory)
            taken += 1
            await readAgain(factory)
            standings[key] = nil
        } catch SigningEnd.cancelled {
            standings[key]?.going = nil
        } catch SigningEnd.gone {
            isKeyGone = true
            standings[key]?.going = nil
        } catch SigningEnd.failed {
            standings[key]?.going = nil
            standings[key]?.problem = Self.notSigned
        } catch let error as LinkError where error.isCut && ask.isMention && link.writesOnce {
            let its = Unanswered(
                ask: ask, answer: answer, request: request, since: since ?? factory.now)
            waitForTheMac(its, key, in: factory)
        } catch {
            await failed(error, ask, key, in: factory)
        }
    }

    // MARK: Without a result

    /// The answer stays on its way until the Mac is back, for a while.
    private func waitForTheMac(_ its: Unanswered, _ key: Key, in factory: FactoryStore) {
        unanswered[key] = its
        let left = max(0, Self.recent - abs(factory.now - its.since))
        Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(left))
            guard let self, unanswered[key]?.request == its.request else { return }
            await drop(key, in: factory)
        }
    }

    /// The Mac is reached again: what had no result goes once more, by the
    /// same id, or is dropped if that was too long ago.
    func goOn(in factory: FactoryStore) {
        for (key, its) in unanswered where key.factory == factory.id {
            guard abs(factory.now - its.since) < Self.recent else {
                Task { await drop(key, in: factory) }
                continue
            }
            unanswered[key] = nil
            Task {
                await carry(
                    its.answer, to: its.ask, by: its.request, since: its.since, in: factory)
            }
        }
    }

    /// It didn't arrive in time. That's said once the Mac was asked whether
    /// the ask still waits, which has to wait for the Mac itself.
    private func drop(_ key: Key, in factory: FactoryStore) async {
        guard factory.isConnected else {
            standings[key]?.going = nil
            return
        }
        guard let its = unanswered.removeValue(forKey: key) else { return }
        standings[key, default: Standing()].going = its.answer
        await failed(LinkError.cut, its.ask, key, in: factory)
    }

    private func send(
        _ answer: Given, to ask: ApprovalInfo, by id: UUID, in factory: FactoryStore
    ) async throws {
        switch answer {
        case .once: try await resolve(.once, ask, id, in: factory)
        case .deny: try await resolve(.deny, ask, id, in: factory)
        case .choice(let choice):
            try await reply(ReplyParams(factory: factory.id, id: ask.id, choice: choice, requestId: id))
        case .words(let words):
            try await reply(ReplyParams(factory: factory.id, id: ask.id, text: words, requestId: id))
        }
    }

    private func resolve(
        _ answer: AnswerParams.Answer, _ ask: ApprovalInfo, _ id: UUID, in factory: FactoryStore
    ) async throws {
        var its = AnswerParams(factory: factory.id, id: ask.id, answer: answer, requestId: id)
        if ask.ask.isSigned {
            // `takes` made sure of the first, and `way` offers none without
            // the second.
            guard let shown = ask.shown, case .signed(let signer) = link.answerMeans else {
                throw SigningEnd.cancelled
            }
            let signature = try await signer.sign(
                ToSign(factory: factory.id, ask: ask.id, answer: answer, shown: shown, requestId: id))
            its.signed = AnswerParams.Signed(shown: shown, signature: signature)
            // You may have left the app while it asked for your face.
            guard factory.isConnected else { throw LinkError.notConnected }
        }
        let params = try Wire.encode(its)
        _ = try await writes.during { try await link.call(.approvalResolve, params) }
    }

    private func reply(_ its: ReplyParams) async throws {
        let params = try Wire.encode(its)
        _ = try await writes.during { try await link.call(.questionAnswer, params) }
    }

    private func readAgain(_ factory: FactoryStore) async {
        factory.ask(.asks)
        await factory.settled()
    }

    private func failed(
        _ error: any Error, _ ask: ApprovalInfo, _ key: Key, in factory: FactoryStore
    ) async {
        refused += 1
        var problem = Self.lost
        var isConflict = false
        if case LinkError.refused(let refusal) = error {
            problem = refusal.message
            isConflict = refusal.code == RpcError.conflict
            if refusal.code == RpcError.forbidden {
                switch refusal.message {
                case Self.macOnly: isTaken = false
                case Self.badSignature: problem = Self.notAccepted
                default: break
                }
            }
        } else if case LinkError.tooLong = error {
            problem = FactoryStore.tooLong
        }
        // It may have been answered meanwhile, or this answer was taken after
        // all: then it's gone, and nothing is said.
        await readAgain(factory)
        guard standings[key] != nil else { return }
        standings[key]?.going = nil
        guard let now = factory.asks.value?.first(where: { $0.id == ask.id }) else {
            standings[key] = nil
            return
        }
        if isConflict, now != ask {
            standings[key]?.hasChanged = true
            letRest(key)
        } else {
            standings[key]?.problem = problem
        }
    }
}

extension PhoneAnswers.Standing {
    /// What stands under the answers beside why they're off, in the app's
    /// words.
    public var note: String? { hasChanged ? PhoneAnswers.changed : nil }
}

extension Ask {
    /// Whether a phone signs its answer (docs/spec-relay.md §6.1).
    var isSigned: Bool {
        switch self {
        case .permission, .budget, .runStart, .gate: true
        default: false
        }
    }
}

extension LinkError {
    /// Whether the connection was gone, before it was sent or after.
    fileprivate var isCut: Bool { self == .cut || self == .notConnected }
}

extension ApprovalInfo {
    fileprivate var isMention: Bool { if case .mention = ask { true } else { false } }

    /// Whether a phone may give this answer to it. What it may not is refused
    /// here before forged refuses it.
    func takes(_ answer: PhoneAnswers.Given) -> Bool {
        switch (ask, answer) {
        case (.mention, .once), (.mention, .deny): true
        case (_, .once), (_, .deny): ask.isSigned && shown != nil
        case (.question(let question), .choice(let choice)):
            (1...max(1, question.choices.count)).contains(choice) && !question.choices.isEmpty
        case (.question, .words(let words)):
            !words.allSatisfy(\.isWhitespace) && words.unicodeScalars.count <= Answering.most
        default: false
        }
    }
}
