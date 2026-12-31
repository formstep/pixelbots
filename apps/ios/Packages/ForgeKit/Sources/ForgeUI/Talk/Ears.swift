import SwiftUI

/// What hears you: the microphone, and what makes words of it. A test brings
/// its own.
struct Ears: Sendable {
    /// Whether the app may hear you. The system asks you the first time.
    var mayHear: @Sendable () async -> Bool
    /// Hears from now on, until it's closed.
    var listen: @MainActor @Sendable () throws -> any Listening
    /// What was said so far, each time it's known better, until all of it is.
    var words:
        @Sendable (AsyncStream<Sound>, @escaping @MainActor (String) -> Void) async throws -> Void

    /// This device's.
    static let here = Ears(
        mayHear: { await Microphone.mayHear() }, listen: { try Microphone() },
        words: { try await Hearing.words(in: $0, $1) })
}

/// Something that hears until it's closed.
@MainActor
protocol Listening: AnyObject {
    var sound: AsyncStream<Sound> { get }
    func close()
}

extension EnvironmentValues {
    /// None where this device can't make words of your language by itself, and
    /// until that's known: then there's no button to talk.
    @Entry var ears: Ears?
}

extension View {
    /// Finds out whether this device understands you. `always` is for a
    /// script that takes pictures where it doesn't, as in the Simulator: the
    /// button to talk is there as on a phone, and says why it can't hear.
    public func listens(always: Bool = false) -> some View { modifier(Listens(always: always)) }
}

private struct Listens: ViewModifier {
    let always: Bool

    @State private var ears: Ears?

    func body(content: Content) -> some View {
        content
            .environment(\.ears, always ? .here : ears)
            .task { ears = await Hearing.knowsYourLanguage() ? .here : nil }
    }
}
