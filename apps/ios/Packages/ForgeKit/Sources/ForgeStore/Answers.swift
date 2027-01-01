import ForgeLink
import ForgeWire
import Foundation

/// Your answers in the Mac app. Each gives what to say if it wasn't taken.
/// They go only over a link to the forged on a Mac: a phone's can't carry
/// them, and forged refuses it all but `once` and `deny`.
extension FactoryStore {
    /// `command` is the one you edited, which runs instead; `words` go with a
    /// no.
    public func answer(
        _ ask: Int, _ answer: DeskAnswerParams.Answer, command: String? = nil, words: String? = nil
    ) async -> String? {
        guard answerInteraction.allows(words == nil ? .button : .words, to: ask) else {
            return Unanswered.noWay.said
        }
        let its = DeskAnswerParams(
            factory: id, id: ask, answer: answer, command: command, words: words)
        return await answered { try await $0.call(.approvalResolve, Wire.encode(its)) }
    }

    /// To a question: one of its choices, the first being 1.
    public func answer(question: Int, choice: Int) async -> String? {
        guard answerInteraction.allows(.button, to: question) else { return Unanswered.noWay.said }
        let its = ReplyParams(factory: id, id: question, choice: choice)
        return await answered { try await $0.call(.questionAnswer, Wire.encode(its)) }
    }

    public func answer(question: Int, words: String) async -> String? {
        guard answerInteraction.allows(.words, to: question) else { return Unanswered.noWay.said }
        let its = ReplyParams(factory: id, id: question, text: words)
        return await answered { try await $0.call(.questionAnswer, Wire.encode(its)) }
    }

    /// The text a proposal would write, or what to say if it can't be read.
    public func proposal(_ ask: Int) async -> Result<ProposalText, Unanswered> {
        guard let link = link as? any DeskLink else { return .failure(.noWay) }
        do {
            let its = ApprovalParams(factory: id, id: ask)
            let read: ProposalText = try await link.call(.proposalGet, its)
            return .success(read)
        } catch {
            return .failure(Unanswered(error))
        }
    }

    /// Yours in place of the bot's. It still waits for your answer.
    public func write(_ text: String, proposal: Int) async -> String? {
        let its = ProposalEditParams(factory: id, id: proposal, content: text)
        return await answered { try await $0.call(.proposalEdit, Wire.encode(its)) }
    }

    private func answered(_ call: (any DeskLink) async throws -> Data) async -> String? {
        guard let link = link as? any DeskLink else { return Unanswered.noWay.said }
        defer { ask(.asks) }
        do {
            _ = try await call(link)
            return nil
        } catch {
            return Unanswered(error).said
        }
    }
}

/// Why something you asked for wasn't done, in words.
public struct Unanswered: Error, Hashable, Sendable {
    public let said: String

    static let noWay = Unanswered(said: "This app can't do that from here.")

    private init(said: String) { self.said = said }

    @MainActor init(_ error: any Error) {
        said = FactoryStore.words(for: error) ?? FactoryStore.notReached
    }
}
