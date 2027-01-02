#if DEBUG
import AppKit
import SwiftUI

/// `-picture <file>`: the app draws its window into a file and quits, so that
/// a script can look at a page while the screen is locked. It's a window of
/// its own, as none opens then. The sidebar is white in it and the
/// glass has no blur: the window server draws those.
enum Picture {
    @MainActor
    static func take(of page: some View, into file: String, after seconds: Double) async {
        let window = NSWindow(
            contentRect: CGRect(x: 0, y: 0, width: 1_314, height: 834),
            styleMask: [.titled, .closable, .resizable, .fullSizeContentView], backing: .buffered,
            defer: false)
        window.titlebarAppearsTransparent = true
        window.contentView = NSHostingView(rootView: page)
        // Render the view tree directly. Ordering this window in would interrupt
        // the foreground app for each screenshot in a batch.
        window.contentView?.layoutSubtreeIfNeeded()
        try? await Task.sleep(for: .seconds(seconds))
        defer { exit(0) }
        guard let view = window.contentView else { return }
        view.layoutSubtreeIfNeeded()
        guard let bitmap = view.bitmapImageRepForCachingDisplay(in: view.bounds)
        else { return }
        view.cacheDisplay(in: view.bounds, to: bitmap)
        try? bitmap.representation(using: .png, properties: [:])?.write(to: URL(filePath: file))
    }
}
#endif
