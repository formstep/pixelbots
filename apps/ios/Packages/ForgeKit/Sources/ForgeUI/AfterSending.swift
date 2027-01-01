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
        let expires = !runs.isEmpty && runs.allSatisfy { run in
            answers.contains { $0.runId == run.id } || run.standing == .known(.asksYou)
                || run.standing == .known(.failed) || Self.isOver(run)
        }
        // A question or failure newer than an answer takes its place. Never
        // infer a reply from a run's truncated `said` field.
        let answer = answers.max { $0.seq < $1.seq }
        let attention = runs.filter { [.known(.asksYou), .known(.failed)].contains($0.standing) }
            .max { $0.updatedAtMs < $1.updatedAtMs }
        if let attention, attention.updatedAtMs >= (answer?.tsMs ?? .min) {
            let needs = attention.standing == .known(.asksYou)
            return Line(
                starts: Starts(bot: attention.bot, .name(inALine(attention.bot)), .words(needs ? " needs you" : " got stuck")),
                mark: needs ? .asksYou : .failed,
                message: answers.last(where: { $0.runId == attention.id })?.id ?? message.id, expires: expires)
        }
        if let answer {
            return Line(
                starts: Starts(bot: answer.author, .name(inALine(answer.author)), .words(" " + (brief(answer.text) ?? fromFirstSentence(answer.text) ?? ""))),
                mark: nil, message: answer.id, expires: expires)
        }
        // Nobody is left to wait for. An answer that still comes takes its place.
        if expires, let last = runs.max(by: { $0.updatedAtMs < $1.updatedAtMs }) {
            let words = last.status == .known(.completed) ? " finished without an answer" : " was stopped"
            return Line(
                starts: Starts(bot: last.bot, .name(inALine(last.bot)), .words(words)),
                mark: nil, message: message.id, expires: true)
        }
        return Line(
            starts: .sent(runs.map(\.bot), "in the chat", isBusy: isBusy && runs.allSatisfy { $0.status == .known(.queued) }),
            mark: runs.isEmpty ? nil : .working, message: message.id, expires: runs.isEmpty)
    }

    private static func isOver(_ run: RunSummary) -> Bool {
        [.known(.completed), .known(.cancelled), .known(.rejected)].contains(run.status)
    }

    func seen(_ line: Line, for time: Duration) {
        guard line.expires, !isGone else { return }
        visible += time
        if visible >= .seconds(15) { isGone = true }
    }

    func announce(_ line: Line) -> Bool { announced.insert(line.starts.words).inserted }
    func dismiss() { isGone = true }
}
