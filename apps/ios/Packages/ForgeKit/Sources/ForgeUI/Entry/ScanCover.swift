import ForgeLink
import ForgeStore
import SwiftUI

/// Scans the pairing code, over whatever screen asked for it. The code is a
/// secret: it goes to `pair` and nowhere else.
struct ScanCover: View {
    let ended: PairingEnd?
    let read: (String) -> CodeReading
    let pair: (String) -> Void
    private let door: CameraDoor

    @State private var scan: CodeScan
    @State private var tries: CameraTries
    /// Every code the camera sees now.
    @State private var inView: [String] = []
    @State private var isPasting = false
    @Environment(\.scenePhase) private var phase

    /// `tried` is the code of the pairing that just failed.
    init(
        ended: PairingEnd?, tried: String?, door: CameraDoor = .system,
        read: @escaping (String) -> CodeReading, pair: @escaping (String) -> Void
    ) {
        (self.ended, self.door, self.read, self.pair) = (ended, door, read, pair)
        _scan = State(initialValue: CodeScan(tried: tried))
        _tries = State(initialValue: CameraTries(door.access(), at: .now))
    }

    /// Whether the camera may run: nothing is over it.
    private var isInFront: Bool { !isPasting && phase == .active }
    private var isLooking: Bool { tries.camera == .on && isInFront }

    var body: some View {
        NavigationStack {
            ScanScreen(
                camera: tries.camera, view: tries.attempt.map(view), attempt: tries.attempt,
                problem: tries.camera == .on ? scan.problem : nil, ended: ended,
                tryAgain: { tries.tryAgain(at: .now) }, paste: { isPasting = true }
            )
            .toolbarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { CloseButton() }
            }
        }
        .sheet(isPresented: $isPasting) { PasteSheet(read: read, pair: pair) }
        .task { if door.access() == .notAsked { await door.ask() } }
        .task(id: isInFront) { await keepTrying() }
        .task(id: isLooking) { await keepLooking() }
    }

    private func view(_ attempt: Int) -> CameraView {
        CameraView(
            isRunning: isInFront, seen: see, started: { tries.started(attempt, at: .now) },
            failed: { tries.failed(attempt, at: .now) })
    }

    /// The camera may have been allowed just now or in Settings, or be free
    /// again, and iOS says nothing of it.
    private func keepTrying() async {
        guard isInFront else { return }
        tries.comeBack(at: .now)
        while !Task.isCancelled {
            var looked = tries
            looked.look(door.access(), at: .now)
            // Mostly nothing changed, and then nothing is drawn again.
            if looked != tries { tries = looked }
            try? await Task.sleep(for: Motion.scan)
        }
    }

    /// What's said depends on how long a code is in view, so it's looked at
    /// again while nothing changes.
    private func keepLooking() async {
        guard isLooking else { return }
        inView = []
        scan.start(at: .now)
        while !Task.isCancelled {
            look()
            try? await Task.sleep(for: Motion.scan)
        }
    }

    private func see(_ texts: [String]) {
        inView = texts
        look()
    }

    private func look() {
        guard isLooking else { return }
        if let code = scan.look(at: inView, .now, reading: read) { pair(code) }
    }
}
