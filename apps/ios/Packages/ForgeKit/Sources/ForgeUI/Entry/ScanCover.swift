import ForgeLink
import ForgeStore
import SwiftUI

/// Scans the pairing code, over whatever screen asked for it. The code is a
/// secret: it goes to `pair` and nowhere else.
struct ScanCover: View {
    let ended: PairingEnd?
    let read: (String) -> CodeReading
    let pair: (String) -> Void

    @State private var scan: CodeScan
    @State private var camera = Camera.now
    /// Every code the camera sees now.
    @State private var inView: [String] = []
    @State private var isPasting = false
    @Environment(\.scenePhase) private var phase

    /// `tried` is the code of the pairing that just failed.
    init(
        ended: PairingEnd?, tried: String?, read: @escaping (String) -> CodeReading,
        pair: @escaping (String) -> Void
    ) {
        (self.ended, self.read, self.pair) = (ended, read, pair)
        _scan = State(initialValue: CodeScan(tried: tried))
    }

    private var isLooking: Bool { camera == .on && !isPasting && phase == .active }

    var body: some View {
        NavigationStack {
            ScanScreen(
                camera: camera, problem: scan.problem, ended: ended, isLooking: isLooking,
                seen: see, failed: { camera = .missing }, paste: { isPasting = true }
            )
            .toolbarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { CloseButton() }
            }
        }
        .sheet(isPresented: $isPasting) { PasteSheet(read: read, pair: pair) }
        .task { await askForCamera() }
        .task(id: isLooking) { await keepLooking() }
        // It may have been allowed in Settings, or be free again.
        .onChange(of: phase) { if phase == .active { camera = .now } }
    }

    private func askForCamera() async {
        guard camera == .asking else { return }
        await Camera.ask()
        camera = .now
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
