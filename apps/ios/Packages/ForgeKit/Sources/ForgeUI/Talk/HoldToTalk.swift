import SwiftUI

/// Hold it and talk; let go and your words stand in the prompt, for you to
/// read before you send them.
struct HoldToTalk: View {
    @Binding var text: String
    @Bindable var talk: Talking
    let ears: Ears

    /// It ends too when the system takes the touch away.
    @GestureState private var isHeld = false
    @Environment(\.scenePhase) private var phase
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        Symbol.talk.drawn(Fixed.discSymbol)
            .foregroundStyle(talk.isOn ? Paint.onAccent : .text)
            .frame(width: Fixed.disc, height: Fixed.disc)
            .background(talk.isOn ? Paint.accentFill.color(scheme) : Color.clear, in: .circle)
            .lighterWhenOver(talk.isOn ? .onAccent : .text)
            .frame(width: Space.tap, height: Space.tap)
            .contentShape(.circle)
            .gesture(DragGesture(minimumDistance: 0).updating($isHeld) { _, isHeld, _ in isHeld = true })
            .onChange(of: isHeld) { if isHeld { talk.begin($text, ears) } else { talk.end() } }
            .onChange(of: phase) { if phase == .background { talk.end() } }
            .onDisappear { talk.end() }
            .sensoryFeedback(.start, trigger: talk.isOn) { _, isOn in isOn }
            .help("Hold to talk")
            .popover(isPresented: $talk.saysProblem) {
                if let problem = talk.problem {
                    NotHeard(problem: problem).presentationCompactAdaptation(.popover)
                }
            }
            .accessibilityElement()
            .accessibilityLabel(Text(talk.isOn ? "Stop listening" : "Talk"))
            .accessibilityAddTraits(.isButton)
            // Holding is no gesture of VoiceOver's: there it's on and off.
            .accessibilityAction { if talk.isOn { talk.end() } else { talk.begin($text, ears) } }
    }
}

/// Why nothing was heard, and what to do.
struct NotHeard: View {
    let problem: Talking.Problem

    @Environment(\.openURL) private var open

    var body: some View {
        VStack(alignment: .leading, spacing: Space.s) {
            Text(verbatim: words).type(.body).fixedSize(horizontal: false, vertical: true)
            if problem == .microphone, let settings = Self.settings {
                Button("Open Settings") { open(settings) }.type(.headline)
            }
        }
        .foregroundStyle(Paint.text)
        .padding(Space.l)
    }

    private var words: String {
        switch problem {
        case .microphone: "Pixelbots can't hear you. Allow the microphone in Settings."
        case .language: "Your language can't be turned into text here yet."
        case .short: "Hold the button while you talk."
        case .unheard: "That wasn't heard. Hold the button and try again."
        }
    }

    private static let settings: URL? = {
        #if os(iOS)
            URL(string: UIApplication.openSettingsURLString)
        #else
            URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone")
        #endif
    }()
}
