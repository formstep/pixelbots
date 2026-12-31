import ForgeLink
import SwiftUI

/// The finder, and the way on without it (docs/spec-ios.md §5.1).
struct ScanScreen: View {
    let camera: Camera
    var view: CameraView?
    /// Which try `view` is of: each is a new one.
    var attempt: Int?
    /// What's wrong with the code in view.
    let problem: String?
    /// How the last pairing failed, where no screen under this one says it.
    let ended: PairingEnd?
    var tryAgain: () -> Void = {}
    let paste: () -> Void

    var body: some View {
        Alone(isHigh: true) {
            Finder(camera: camera, view: view, attempt: attempt)
            if let problem, camera.hasPicture { Refusal(words: problem) } else { AloneWords(camera.words) }
        } foot: {
            EntryFailure(ended)
            // One is enough: the failure's opens the same page.
            if camera == .refused, ended != .faceIDOff { SettingsButton() }
            if camera.canTryAgain {
                WideButton("Try again", act: tryAgain).disabled(camera == .retrying)
            }
            WideButton("Paste the code instead", .plain, act: paste)
        }
        .onChange(of: problem) { _, problem in
            if let problem { AccessibilityNotification.Announcement(problem).post() }
        }
        .onChange(of: camera) { _, camera in
            if camera == .failed { AccessibilityNotification.Announcement(camera.words).post() }
        }
    }
}
