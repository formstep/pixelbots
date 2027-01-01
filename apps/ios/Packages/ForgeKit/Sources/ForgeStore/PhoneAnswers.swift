import ForgeLink
import ForgeText
import ForgeWire
import Foundation
import Observation

/// Your answers to a Mac from another device: which can be given, those that
/// are on their way, and what came of them (docs/spec-ios.md §6.8). An answer
/// is never held for later than two minutes: it would land on something else
/// than what you saw.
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

        public var interaction: AnswerInteraction.Answer {
            if case .words = self { .words } else { .button }
        }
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

    /// An answer as the Mac gets it, signed where it has to be.
    private struct Request {
        let ask: ApprovalInfo
        let answer: Given
        let id: UUID
        let method: ForgeWire.Method
        let params: Data
    }

    /// One whose connection ended before its result.
    private struct Unanswered {
        let request: Request
        /// When that was first so.
        let since: Int
    }

    private struct Entry {
        var standing = Standing()
        /// While its answer waits for the Mac.
        var unanswered: Unanswered?
    }

    private var entries: [Key: Entry] = [:]
    /// The Mac's name, and whether it takes signed answers, as its last hello
    /// said.
    private var mac = ""
    private var isTaken = true
    private var isKeyGone = false
    /// How often the Mac took an answer, and how often it or this device
    /// didn't.
    public private(set) var taken = 0
    /// An acknowledged answer, not a disappearance or a local optimistic tap.
    public struct Taken: Hashable, Sendable {
        public let factory: String
        public let ask: ApprovalInfo
        public let answer: Given
    }
    public private(set) var lastTaken: Taken?
    public private(set) var refused = 0
    /// Whether iOS asks for your face, or did a moment ago: its dialog stands
    /// over the app, which isn't left by that.
    public var isSigning: Bool { signing > 0 }
    private var signing = 0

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
        case _ where !isTaken: .off(mac: mac)
        case .unsigned: .noKey
        case .keyGone: .keyGone
        case .signed: isKeyGone ? .keyGone : .all
        }
    }

    public func standing(of ask: Int, in factory: FactoryStore) -> Standing {
        entries[Key(factory: factory.id, ask: ask)]?.standing ?? Standing()
    }

    func opened(_ hello: Hello) { (mac, isTaken) = (hello.mac, hello.signedAnswers != false) }

    // MARK: What's on the screen

    /// What waits was read again: an ask that's still there may be another
    /// now.
    public func look(at new: [ApprovalInfo], after old: [ApprovalInfo], in factory: FactoryStore) {
        let oneWent = old.contains { before in !new.contains { $0.id == before.id } }
        for ask in new {
            guard let before = old.first(where: { $0.id == ask.id }) else { continue }
            let key = Key(factory: factory.id, ask: ask.id)
            if before != ask {
                entries[key, default: Entry()].standing.hasChanged = true
                entries[key]?.standing.problem = nil
            }
            // A disappearance can move another ask under the pointer too.
            if before != ask || oneWent {
                if entries[key] == nil { entries[key] = Entry() }
                letRest(key)
            }
        }
        for ask in old where !new.contains(where: { $0.id == ask.id }) {
            entries[Key(factory: factory.id, ask: ask.id)] = nil
        }
    }

    private func letRest(_ key: Key) {
        entries[key]?.standing.isResting = true
        Task { [weak self, rest] in
            try? await Task.sleep(for: rest)
            self?.entries[key]?.standing.isResting = false
        }
    }

    // MARK: Answering

    /// Gives an answer to an ask as it stands on the screen. One tap gives
    /// one: while it's on its way there's no other.
    public func give(_ answer: Given, to ask: ApprovalInfo, in factory: FactoryStore) async {
        let key = Key(factory: factory.id, ask: ask.id)
        let before = entries[key]?.standing ?? Standing()
        guard factory.answerInteraction.allows(answer.interaction, to: ask.id),
            factory.isConnected, brings(ask), before.takesAnswers, ask.takes(answer), !ask.holdsMore
        else { return }
        var now = before
        (now.going, now.problem) = (answer, nil)
        entries[key] = Entry(standing: now)
        do {
            let request = try await request(answer, to: ask, in: factory)
            guard factory.answerInteraction.allows(answer.interaction, to: ask.id) else {
                entries[key]?.standing.going = nil
                return
            }
            await carry(request, in: factory)
        } catch SigningEnd.cancelled {
            entries[key]?.standing.going = nil
        } catch SigningEnd.gone {
            isKeyGone = true
            entries[key]?.standing.going = nil
        } catch {
            entries[key]?.standing.going = nil
            entries[key]?.standing.problem = Self.notSigned
        }
    }

    /// Whether an answer to it can be given from here.
    private func brings(_ ask: ApprovalInfo) -> Bool {
        ask.ask.isSigned ? way == .all : way != .notYet
    }

    /// `since` is when the same request had no result before.
    private func carry(_ request: Request, since: Int? = nil, in factory: FactoryStore) async {
        let key = Key(factory: factory.id, ask: request.ask.id)
        do {
            // The Mac may have gone while iOS asked for your face.
            guard factory.isConnected else { throw LinkError.notConnected }
            _ = try await writes.during { try await link.call(request.method, request.params) }
            taken += 1
            lastTaken = Taken(factory: factory.id, ask: request.ask, answer: request.answer)
            await readAgain(factory)
            entries[key] = nil
        } catch let error as LinkError where error.isCut && link.writesOnce {
            waitForTheMac(
                Unanswered(request: request, since: since ?? factory.now), key, in: factory)
        } catch {
            await failed(error, request.ask, key, in: factory)
        }
    }

    // MARK: Without a result

    /// The answer stays on its way until the Mac is back, for a while.
    private func waitForTheMac(_ its: Unanswered, _ key: Key, in factory: FactoryStore) {
        entries[key, default: Entry()].unanswered = its
        entries[key]?.standing.going = its.request.answer
        let left = max(0, Self.recent - abs(factory.now - its.since))
        Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(left))
            guard let self, entries[key]?.unanswered?.request.id == its.request.id else { return }
            await drop(key, in: factory)
        }
    }

    /// The Mac is reached again: what had no result goes once more, by the
    /// same id and with the same signature, or is dropped if that was too long ago.
    func goOn(in factory: FactoryStore) {
        for (key, entry) in entries where key.factory == factory.id {
            guard let its = entry.unanswered else { continue }
            guard abs(factory.now - its.since) < Self.recent else {
                Task { await drop(key, in: factory) }
                continue
            }
            entries[key]?.unanswered = nil
            Task { await carry(its.request, since: its.since, in: factory) }
        }
    }

    /// It didn't arrive in time. That's said once the Mac was asked whether
    /// the ask still waits, which has to wait for the Mac itself.
    private func drop(_ key: Key, in factory: FactoryStore) async {
        guard factory.isConnected else {
            entries[key]?.standing.going = nil
            return
        }
        guard let its = entries[key]?.unanswered else { return }
        entries[key]?.unanswered = nil
        entries[key]?.standing.going = its.request.answer
        await failed(LinkError.cut, its.request.ask, key, in: factory)
    }

    // MARK: The request

    private func request(
        _ answer: Given, to ask: ApprovalInfo, in factory: FactoryStore
    ) async throws -> Request {
        let id = UUID()
        let (method, params): (ForgeWire.Method, Data) =
            switch answer {
            case .once: (.approvalResolve, try await resolving(ask, .once, by: id, in: factory))
            case .deny: (.approvalResolve, try await resolving(ask, .deny, by: id, in: factory))
            case .choice(let choice):
                (
                    .questionAnswer,
                    try Wire.encode(
                        ReplyParams(factory: factory.id, id: ask.id, choice: choice, requestId: id))
                )
            case .words(let words):
                (
                    .questionAnswer,
                    try Wire.encode(
                        ReplyParams(factory: factory.id, id: ask.id, text: words, requestId: id))
                )
            }
        return Request(ask: ask, answer: answer, id: id, method: method, params: params)
    }

    private func resolving(
        _ ask: ApprovalInfo, _ answer: AnswerParams.Answer, by id: UUID, in factory: FactoryStore
    ) async throws -> Data {
        var its = AnswerParams(factory: factory.id, id: ask.id, answer: answer, requestId: id)
        if ask.ask.isSigned {
            // `takes` made sure of the first, and `brings` of the second.
            guard let shown = ask.shown, case .signed(let signer) = link.answerMeans else {
                throw SigningEnd.cancelled
            }
            signing += 1
            defer { stopsSigning() }
            let signature = try await signer.sign(
                ToSign(factory: factory.id, ask: ask.id, answer: answer, shown: shown, requestId: id))
            its.signed = AnswerParams.Signed(shown: shown, signature: signature)
        }
        return try Wire.encode(its)
    }

    /// iOS's dialog takes a moment to go once it has its answer.
    private func stopsSigning() {
        Task {
            try? await Task.sleep(for: .seconds(1))
            signing -= 1
        }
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
        guard entries[key] != nil else { return }
        entries[key]?.standing.going = nil
        guard let now = factory.asks.value?.first(where: { $0.id == ask.id }) else {
            entries[key] = nil
            return
        }
        if isConflict, now != ask {
            entries[key]?.standing.hasChanged = true
            letRest(key)
        } else {
            entries[key]?.standing.problem = problem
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
        case .permission, .budget, .runStart, .gate, .done: true
        default: false
        }
    }
}

extension LinkError {
    /// Whether the connection was gone, before it was sent or after.
    fileprivate var isCut: Bool { self == .cut || self == .notConnected }
}

extension ApprovalInfo {
    /// Whether a phone may give this answer to it. What it may not is refused
    /// here before forged refuses it.
    func takes(_ answer: PhoneAnswers.Given) -> Bool {
        switch (ask, answer) {
        case (.mention, .once), (.mention, .deny): true
        // A no needs words. Those go through card chat, not an unsigned
        // addition to the yes/no signature (spec-relay §6.1).
        case (.done, .deny): false
        case (_, .once), (_, .deny): ask.isSigned && shown != nil
        case (.question(let question), .choice(let choice)):
            (1...max(1, question.choices.count)).contains(choice) && !question.choices.isEmpty
        case (.question, .words(let words)):
            !words.allSatisfy(\.isWhitespace) && words.unicodeScalars.count <= Answering.most
        default: false
        }
    }
}
