import AVFoundation
import Speech

/// Turns speech into words with Apple's own recognizer, on this device:
/// nothing that's said leaves it.
struct Hearing {
    enum Failure: Error {
        /// The recognizer doesn't know your language.
        case language
        /// You didn't let the app hear you, or there's no microphone.
        case microphone
    }

    /// Whether the recognizer is on this device and knows your language.
    static func knowsYourLanguage() async -> Bool {
        await language() != nil
    }

    private static func language() async -> Locale? {
        guard SpeechTranscriber.isAvailable else { return nil }
        return await language(of: Locale.preferredLanguages) {
            await SpeechTranscriber.supportedLocale(equivalentTo: $0)
        }
    }

    /// The language to listen for: the first of yours, if it's `known`. Not
    /// the app's, which is English whatever you speak, and not your second,
    /// as which one you talk in can't be told.
    static func language(
        of yours: [String], known: @Sendable (Locale) async -> Locale?
    ) async -> Locale? {
        guard let first = yours.first else { return nil }
        return await known(Locale(identifier: first))
    }

    /// What was said so far, each time it's known better. It ends once
    /// `sound` has ended and all of it was heard.
    static func words(
        in sound: AsyncStream<Sound>, _ take: @escaping @MainActor (String) -> Void
    ) async throws {
        guard let locale = await language() else { throw Failure.language }
        let transcriber = SpeechTranscriber(locale: locale, preset: .progressiveTranscription)
        // The language's model, once: Apple gives it to the whole device.
        if let missing = try await AssetInventory.assetInstallationRequest(supporting: [transcriber]) {
            try await missing.downloadAndInstall()
        }
        guard let format = await SpeechAnalyzer.bestAvailableAudioFormat(
            compatibleWith: [transcriber])
        else { throw Failure.language }
        let analyzer = SpeechAnalyzer(modules: [transcriber])
        let (input, feed) = AsyncStream<AnalyzerInput>.makeStream()
        try await analyzer.start(inputSequence: input)
        let feeding = Task {
            var made: AVAudioConverter?
            for await piece in sound {
                let buffer = AVAudioPCMBuffer(copying: piece)
                if made?.inputFormat != buffer.format {
                    made = AVAudioConverter(from: buffer.format, to: format)
                }
                if let heard = made?.converted(buffer, to: format) {
                    feed.yield(AnalyzerInput(buffer: heard))
                }
            }
            feed.finish()
            try await analyzer.finalizeAndFinishThroughEndOfInput()
        }
        defer { feeding.cancel() }
        var known = ""
        for try await result in transcriber.results {
            let words = String(result.text.characters)
            await take(known + words)
            if result.isFinal { known += words }
        }
    }
}

/// A piece of sound.
typealias Sound = AVReadOnlyAudioPCMBuffer

extension AVAudioConverter {
    fileprivate func converted(
        _ buffer: AVAudioPCMBuffer, to format: AVAudioFormat
    ) -> AVAudioPCMBuffer? {
        let ratio = format.sampleRate / buffer.format.sampleRate
        let room = AVAudioFrameCount((Double(buffer.frameLength) * ratio).rounded(.up)) + 1
        guard let out = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: room) else { return nil }
        let given = Given(buffer)
        var error: NSError?
        convert(to: out, error: &error) { _, status in
            let next = given.take()
            status.pointee = next == nil ? .noDataNow : .haveData
            return next
        }
        return error == nil && out.frameLength > 0 ? out : nil
    }

    /// Gives a buffer once. The converter asks on the thread it's called on.
    private final class Given: @unchecked Sendable {
        private var buffer: AVAudioPCMBuffer?

        init(_ buffer: AVAudioPCMBuffer) { self.buffer = buffer }

        func take() -> AVAudioPCMBuffer? {
            defer { buffer = nil }
            return buffer
        }
    }
}
