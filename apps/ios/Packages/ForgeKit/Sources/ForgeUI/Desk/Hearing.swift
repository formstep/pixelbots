#if os(macOS)
import AVFoundation
import Speech

/// Turns speech into words with Apple's own recognizer, on this Mac: nothing
/// that's said leaves it.
struct Hearing {
    enum Failure: Error {
        /// The recognizer doesn't know the Mac's language.
        case language
        /// You didn't let the app hear you, or there's no microphone.
        case microphone
    }

    /// What was said so far, each time it's known better. It ends once
    /// `sound` has ended and all of it was heard.
    static func words(
        in sound: AsyncStream<Sound>, _ take: @escaping @MainActor (String) -> Void
    ) async throws {
        guard let locale = await SpeechTranscriber.supportedLocale(equivalentTo: .current) else {
            throw Failure.language
        }
        let transcriber = SpeechTranscriber(locale: locale, preset: .progressiveTranscription)
        // The language's model, once: Apple gives it to the whole Mac.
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
                let buffer = piece.buffer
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

/// A piece of sound. Whoever makes one doesn't touch it again.
struct Sound: @unchecked Sendable {
    let buffer: AVAudioPCMBuffer
}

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

/// The microphone, from when it's made until it's closed.
final class Microphone {
    let sound: AsyncStream<Sound>
    private let more: AsyncStream<Sound>.Continuation
    private let engine = AVAudioEngine()

    init() async throws {
        (sound, more) = AsyncStream.makeStream()
        guard await AVCaptureDevice.requestAccess(for: .audio) else {
            throw Hearing.Failure.microphone
        }
        let format = engine.inputNode.outputFormat(forBus: 0)
        guard format.sampleRate > 0, format.channelCount > 0 else {
            throw Hearing.Failure.microphone
        }
        Self.listen(to: engine.inputNode, format, more)
        try engine.start()
    }

    /// Its block runs on the audio's own thread, so it's made where nothing
    /// is the main actor's.
    private nonisolated static func listen(
        to node: AVAudioInputNode, _ format: AVAudioFormat,
        _ more: AsyncStream<Sound>.Continuation
    ) {
        node.installTap(onBus: 0, bufferSize: 4_096, format: format) { buffer, _ in
            // The engine uses its buffer again.
            guard let own = buffer.copy() as? AVAudioPCMBuffer else { return }
            more.yield(Sound(buffer: own))
        }
    }

    func close() {
        engine.inputNode.removeTap(onBus: 0)
        engine.stop()
        more.finish()
    }
}
#endif
