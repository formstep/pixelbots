import ForgeStore
import ForgeText
import ForgeWire
import Foundation
import Observation

/// A window's last sent message, kept in memory across its pages, not in a
/// Dock's lifetime. Only visible, settled time uses up its fifteen seconds.
@MainActor @Observable
final class AfterSending {
    struct Line: Equatable {
        let starts: Starts
        let mark: Standing?
        let message: String
        let expires: Bool
        var isFromOutside = false
    }

    let message: MessageInfo
    let runs: [RunSummary]
    let talk: Talk
    private let isBusy: Bool
    private(set) var isGone = false
    private var visible = Duration.zero
    private var announced: Set<String> = []

    init(message: MessageInfo, runs: [RunSummary], talk: Talk, isBusy: Bool) {
        (self.message, self.runs, self.talk, self.isBusy) = (message, runs, talk, isBusy)
    }

    func resolve(runs current: [RunSummary], messages: [MessageInfo]) -> Line {
        let runs = runs.map { original in current.first { $0.id == original.id } ?? original }
        let ids = Set(runs.map(\.id))
        let answers = messages.filter {
            $0.seq > message.seq && $0.authorKind == .known(.bot) && $0.runId.map(ids.contains) == true
        }
        // Compute this once for both the lifetime and the waiting names.
        let waiting = runs.filter { run in
            !answers.contains { $0.runId == run.id } && run.standing != .known(.asksYou)
                && run.standing != .known(.failed) && !run.endedShort && !run.hasEnded
        }
        let expires = waiting.isEmpty
        // A question or failure newer than an answer takes its place. Never
        // infer a reply from a run's truncated `said` field.
        let answer = answers.max { $0.seq < $1.seq }
        let attention = runs.filter {
            [.known(.asksYou), .known(.failed)].contains($0.standing)
                || [.known(.interrupted), .known(.suspended)].contains($0.status)
        }.max { $0.updatedAtMs < $1.updatedAtMs }
        if let attention, attention.updatedAtMs >= (answer?.tsMs ?? .min) {
            let words = switch attention.standing {
            case .known(.asksYou): "needs you"
            case .known(.failed): "got stuck"
            default: attention.state.word
            }
            return Line(
                starts: Starts(bot: attention.bot, .name(inALine(attention.bot)), .words(" " + words)),
                mark: attention.state,
                message: answers.last(where: { $0.runId == attention.id })?.id ?? message.id, expires: expires)
        }
        if let answer {
            // Only the Mac's list says what a run had read from outside, and it
            // may be older than the answer, or not have the run. Until it's
            // known, the line says that it answered and not with which words.
            let run = current.first { $0.id == answer.runId }
            let isFromOutside = run?.taintSources?.isEmpty == false
            guard let run, isFromOutside || run.hasEnded || run.updatedAtMs >= answer.tsMs else {
                return Line(
                    starts: Starts(bot: answer.author, .name(inALine(answer.author)), .words(" answered")),
                    mark: nil, message: answer.id, expires: expires)
            }
            var starts = Starts(bot: answer.author, .name(inALine(answer.author)), .words(" " + (brief(answer.text) ?? fromFirstSentence(answer.text) ?? "")))
            if isFromOutside { starts.parts.insert(.words("From outside: "), at: 0) }
            return Line(starts: starts, mark: nil, message: answer.id, expires: expires, isFromOutside: isFromOutside)
        }
        // Nobody is left to wait for. An answer that still comes takes its place.
        if expires, let last = runs.max(by: { $0.updatedAtMs < $1.updatedAtMs }) {
            let words = last.status == .known(.completed) ? " finished without an answer" : " was stopped"
            return Line(
                starts: Starts(bot: last.bot, .name(inALine(last.bot)), .words(words)),
                mark: nil, message: message.id, expires: true)
        }
        return Line(
            starts: .sent(waiting.map(\.bot), "in the chat", isBusy: isBusy && waiting.allSatisfy { $0.status == .known(.queued) }),
            mark: waiting.isEmpty ? nil : .working, message: message.id, expires: runs.isEmpty)
    }

    func seen(_ line: Line, for time: Duration) {
        guard line.expires, !isGone else { return }
        visible += time
        if visible >= .seconds(15) { isGone = true }
    }

    func announce(_ line: Line) -> Bool { announced.insert(line.starts.words).inserted }
    func dismiss() { isGone = true }
}
