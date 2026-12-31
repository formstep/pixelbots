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

    private var standings: [Key: Standing] = [:]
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

    init(_ link: any Link, rest: Duration = .seconds(2)) {
        (self.link, self.rest) = (link, rest)
    }

    public var way: AskPage.Way {
        switch link.answerMeans {
        case .none: .notYet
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
        guard factory.isConnected, before.takesAnswers, ask.takes(answer), !ask.holdsMore else { return }
        var now = before
        (now.going, now.problem) = (answer, nil)
        standings[key] = now
        do {
            try await send(answer, to: ask, in: factory)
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
        } catch {
            await failed(error, ask, key, in: factory)
        }
    }

    private func send(_ answer: Given, to ask: ApprovalInfo, in factory: FactoryStore) async throws {
        let id = UUID()
        switch answer {
        case .once: try await resolve(.once, ask, id, in: factory)
        case .deny: try await resolve(.deny, ask, id, in: factory)
        case .choice(let choice):
            try await reply(ReplyParams(factory: factory.id, id: ask.id, choice: choice))
        case .words(let words):
            try await reply(ReplyParams(factory: factory.id, id: ask.id, text: words))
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
        }
        _ = try await link.call(.approvalResolve, Wire.encode(its))
    }

    /// Only the made-up factory takes one yet: `question.answer` joins what a
    /// phone may call with step R9 of docs/spec-relay.md.
    private func reply(_ its: ReplyParams) async throws {
        guard let link = link as? any DeskLink else { throw LinkError.notConnected }
        _ = try await link.call(.questionAnswer, Wire.encode(its))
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

extension ApprovalInfo {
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
