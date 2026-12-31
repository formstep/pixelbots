import ForgeLink
import SwiftUI

/// The finder, and the way on without it (docs/spec-ios.md §5.1).
struct ScanScreen: View {
    let camera: Camera
    /// What's wrong with the code in view.
    let problem: String?
    /// How the last pairing failed, where no screen under this one says it.
    let ended: PairingEnd?
    var isLooking = false
    var seen: ([String]) -> Void = { _ in }
    var failed: () -> Void = {}
    let paste: () -> Void

    var body: some View {
        Alone(isHigh: true) {
            Finder(camera: camera, isLooking: isLooking, seen: seen, failed: failed)
            if let problem, camera.hasPicture { Refusal(words: problem) } else { AloneWords(camera.words) }
        } foot: {
            EntryFailure(ended)
            // One is enough: the failure's opens the same page.
            if camera == .refused, ended != .faceIDOff { SettingsButton() }
            WideButton("Paste the code instead", .plain, act: paste)
        }
        .onChange(of: problem) { _, problem in
            if let problem { AccessibilityNotification.Announcement(problem).post() }
        }
    }
}
