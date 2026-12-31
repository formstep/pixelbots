import SwiftUI

/// Your talking, from holding the button until the last word is known.
@MainActor @Observable
final class Talking {
    enum Problem: Error {
        /// The app may not hear you, or there's no microphone.
        case microphone
        case language
        /// The button was let go at once.
        case short
        case unheard
    }

    private(set) var isOn = false
    private(set) var problem: Problem?
    var saysProblem = false

    @ObservationIgnored private var listening: (any Listening)?
    @ObservationIgnored private var hearing: Task<Void, Never>?
    /// How often you began. What ends then is only the last time.
    @ObservationIgnored private var times = 0
    @ObservationIgnored private var began = ContinuousClock.now
    @ObservationIgnored private var wasShort = false
    @ObservationIgnored private let now: () -> ContinuousClock.Instant

    /// Whoever holds it for less only tapped it.
    static let shortest = Duration.milliseconds(300)

    init(now: @escaping () -> ContinuousClock.Instant = { .now }) { self.now = now }

    /// What you say goes after what `text` has. Once you change that yourself,
    /// or send it, what's still heard goes nowhere.
    func begin(_ text: Binding<String>, _ ears: Ears) {
        guard !isOn else { return }
        (isOn, problem, wasShort, began) = (true, nil, false, now())
        times += 1
        let (before, time) = (hearing, times)
        hearing = Task {
            do {
                try await hear(text, ears, time, after: before)
            } catch {
                // It isn't listening, whatever the last time still has to say.
                if time == times { isOn = false }
                await before?.value
                say(Self.problem(error))
            }
            if time == times { (listening, isOn) = (nil, false) }
        }
    }

    func end() {
        guard isOn else { return }
        wasShort = now() - began < Self.shortest
        isOn = false
        listening?.close()
    }

    /// Until it's over, for a test.
    func finished() async { await hearing?.value }

    private func hear(
        _ text: Binding<String>, _ ears: Ears, _ time: Int, after before: Task<Void, Never>?
    ) async throws {
        guard await ears.mayHear() else { throw Problem.microphone }
        // You may have let go while the system asked, and begun again.
        guard isOn, time == times else {
            await before?.value
            if wasShort, time == times { say(.short) }
            return
        }
        let listening = try ears.listen()
        self.listening = listening
        defer { listening.close() }
        // It listens already. What you said before that stands in the prompt
        // first.
        await before?.value
        let written = text.wrappedValue
        let start = written.isEmpty || written.last?.isWhitespace == true ? written : written + " "
        var stands = written
        var heard = false
        try await ears.words(listening.sound) { said in
            let said = said.trimmingCharacters(in: .whitespaces)
            guard !said.isEmpty, text.wrappedValue == stands else { return }
            (stands, heard) = (start + said, true)
            text.wrappedValue = stands
        }
        if wasShort, !heard, time == times { say(.short) }
    }

    private func say(_ problem: Problem) { (self.problem, saysProblem) = (problem, true) }

    private static func problem(_ error: any Error) -> Problem {
        switch error {
        case let problem as Problem: problem
        case Hearing.Failure.microphone: .microphone
        case Hearing.Failure.language: .language
        default: .unheard
        }
    }
}
