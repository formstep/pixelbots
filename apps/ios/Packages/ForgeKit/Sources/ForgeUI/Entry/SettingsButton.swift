import SwiftUI

/// Opens the app's own page in iOS's Settings.
struct SettingsButton: View {
    @Environment(\.openURL) private var openURL

    var body: some View { WideButton("Open Settings", act: open) }

    private func open() {
        if let settingsPage { openURL(settingsPage) }
    }
}
