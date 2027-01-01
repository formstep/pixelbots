import Foundation
import Observation

/// Session-only protection shared by the local and remote answer paths.
/// Writing keeps every answer button off, but not that question's Send.
/// A whole picture blocks both without discarding the underlying draft.
@MainActor @Observable
public final class AnswerInteraction {
    public enum Answer { case button, words }

    public var isEnlarged = false
    /// The own-words field can hold the keyboard before it has any text.
    public var writingOn: Int?
    private var writers: Set<Int> = []
    private var prompts: Set<UUID> = []

    public func writingPrompt(_ isWriting: Bool, in prompt: UUID) {
        if isWriting { prompts.insert(prompt) } else { prompts.remove(prompt) }
    }

    public init() {}

    public func writing(_ isWriting: Bool, on ask: Int) {
        if isWriting { writers.insert(ask) } else { writers.remove(ask) }
    }

    public func allows(_ answer: Answer, to ask: Int) -> Bool {
        guard !isEnlarged, prompts.isEmpty else { return false }
        let writing = writers.union(writingOn.map { [$0] } ?? [])
        switch answer {
        case .button: return writing.isEmpty
        case .words: return writing.isEmpty || writing == [ask]
        }
    }
}
