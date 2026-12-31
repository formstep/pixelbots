#if os(macOS)
import SwiftUI

/// Hold it and talk; let go and your words stand in the prompt, for you to
/// read before you send them.
struct HoldToTalk: View {
    @Binding var text: String

    @State private var talk = Talking()

    var body: some View {
        Image(systemName: "mic.fill")
            .imageScale(.large)
            .foregroundStyle(talk.isOn ? Paint.onAccent : .text)
            .frame(width: Fixed.disc, height: Fixed.disc)
            .background(talk.isOn ? Paint.accentFill : .raised, in: .circle)
            .symbolEffect(.pulse, isActive: talk.isOn)
            .lighterWhenOver(talk.isOn ? .onAccent : .text)
            .frame(width: Space.tap, height: Space.tap)
            .contentShape(.circle)
            .gesture(
                DragGesture(minimumDistance: 0)
                    .onChanged { _ in if !talk.isOn { talk.begin(after: text) { text = $0 } } }
                    .onEnded { _ in talk.end() })
            .help(talk.problem ?? "Hold to talk")
            .popover(isPresented: $talk.saysProblem) {
                Text(verbatim: talk.problem ?? "").type(.body).padding(Space.l)
            }
            .onDisappear { talk.end() }
            .accessibilityElement()
            .accessibilityLabel(Text(talk.isOn ? "Stop listening" : "Talk"))
            .accessibilityAddTraits(.isButton)
            // Holding is no gesture of VoiceOver's: there it's on and off.
            .accessibilityAction {
                if talk.isOn { talk.end() } else { talk.begin(after: text) { text = $0 } }
            }
    }
}

/// One time you talk, from holding the button until the last word is known.
@MainActor @Observable
private final class Talking {
    private(set) var isOn = false
    private(set) var problem: String?
    var saysProblem = false

    @ObservationIgnored private var microphone: Microphone?
    @ObservationIgnored private var hearing: Task<Void, Never>?

    /// `written` stays before what's said.
    func begin(after written: String, _ take: @escaping @MainActor (String) -> Void) {
        guard !isOn else { return }
        (isOn, problem) = (true, nil)
        let before = hearing
        let start = written.isEmpty || written.last?.isWhitespace == true ? written : written + " "
        hearing = Task {
            await before?.value
            do {
                let microphone = try await Microphone()
                self.microphone = microphone
                // You let go while the Mac asked whether it may hear you.
                if !isOn { microphone.close() }
                try await Hearing.words(in: microphone.sound) { said in
                    take(start + said.trimmingCharacters(in: .whitespaces))
                }
            } catch {
                microphone?.close()
                (problem, saysProblem) = (Self.words(for: error), true)
            }
            (microphone, isOn) = (nil, false)
        }
    }

    func end() {
        isOn = false
        microphone?.close()
    }

    private static func words(for error: any Error) -> String {
        switch error {
        case Hearing.Failure.microphone:
            "Forge can't hear you. Allow it in System Settings, Privacy & Security, Microphone."
        case Hearing.Failure.language: "This Mac can't turn your language into text yet."
        default: "That wasn't heard. Hold the button and try again."
        }
    }
}
#endif
