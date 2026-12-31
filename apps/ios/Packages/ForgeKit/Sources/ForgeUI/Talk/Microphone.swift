import AVFoundation

/// The microphone, from when it's made until it's closed. On a phone a call
/// closes it too.
@MainActor
final class Microphone: Listening {
    let sound: AsyncStream<Sound>
    private let more: AsyncStream<Sound>.Continuation
    private let engine = AVAudioEngine()
    private var isClosed = false
    #if os(iOS)
    private var interruptions: Task<Void, Never>?
    #endif

    /// Whether the app may hear you. The system asks you the first time.
    nonisolated static func mayHear() async -> Bool {
        await AVCaptureDevice.requestAccess(for: .audio)
    }

    init() throws {
        (sound, more) = AsyncStream.makeStream()
        #if os(iOS)
        let session = AVAudioSession.sharedInstance()
        try session.setCategory(.record)
        try session.setActive(true)
        #endif
        do {
            let format = engine.inputNode.outputFormat(forBus: 0)
            guard format.sampleRate > 0, format.channelCount > 0 else {
                throw Hearing.Failure.microphone
            }
            try engine.inputNode.installAudioTap(onBus: 0, bufferSize: 4_096, format: format) {
                [more] piece, _ in more.yield(piece)
            }
            try engine.start()
        } catch {
            close()
            throw error
        }
        #if os(iOS)
        interruptions = Task { [weak self] in
            let all = NotificationCenter.default.notifications(
                named: AVAudioSession.interruptionNotification
            ).map { _ in () }
            for await _ in all { self?.close() }
        }
        #endif
    }

    func close() {
        // Once: the sound may be somebody else's by now.
        guard !isClosed else { return }
        isClosed = true
        engine.inputNode.removeTap(onBus: 0)
        engine.stop()
        more.finish()
        #if os(iOS)
        interruptions?.cancel()
        // What played before goes on.
        try? AVAudioSession.sharedInstance().setActive(
            false, options: .notifyOthersOnDeactivation)
        #endif
    }
}
