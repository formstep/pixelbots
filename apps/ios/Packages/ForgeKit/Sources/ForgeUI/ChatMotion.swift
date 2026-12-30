/// Whether anything moves the chat, and who waits until nothing does.
@MainActor
final class ChatMotion {
    private(set) var isOn = false
    private var waiting: [CheckedContinuation<Void, Never>] = []

    #if DEBUG
    /// Told what the chat's motion does, for `Tests/Older234` to time it. No
    /// other way leads there from outside the chat's screen.
    static var onStep: ((String) -> Void)?
    #endif

    static func tells(_ step: @autoclosure () -> String) {
        #if DEBUG
        onStep?(step())
        #endif
    }

    func begins() { isOn = true }

    /// Also for a chat that's left, maybe while it moves: nothing tells how
    /// that ends, and nobody may wait for it.
    func ends() {
        isOn = false
        let waiting = waiting
        self.waiting = []
        waiting.forEach { $0.resume() }
    }

    /// Back once the chat is still. It may have moved again before whoever
    /// waited goes on, so that's looked at anew.
    func isOver() async {
        while isOn {
            await withCheckedContinuation { waiting.append($0) }
        }
    }
}
