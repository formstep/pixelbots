#if os(macOS)
import AppKit
import SwiftUI

/// A sheet doesn't remove the page underneath it. Watch this view's own
/// window, including sheets presented by a child page, not just DeskView.
struct SheetPresence: NSViewRepresentable {
    let changed: (Bool) -> Void

    func makeNSView(context: Context) -> Listener { Listener() }
    func updateNSView(_ view: Listener, context: Context) { view.changed = changed }
    static func dismantleNSView(_ view: Listener, coordinator: ()) { view.stop() }

    final class Listener: NSView {
        var changed: (Bool) -> Void = { _ in }
        private var observers: [NSObjectProtocol] = []

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            stop()
            guard let window else { return }
            // Moving into the window happens during SwiftUI's update.
            Task { @MainActor [weak self, weak window] in
                guard let self, let window, self.window === window else { return }
                changed(window.attachedSheet != nil)
            }
            for (name, hasSheet) in [(NSWindow.willBeginSheetNotification, true), (NSWindow.didEndSheetNotification, false)] {
                observers.append(NotificationCenter.default.addObserver(forName: name, object: window, queue: .main) { [weak self] _ in
                    MainActor.assumeIsolated { self?.changed(hasSheet) }
                })
            }
        }

        override func viewWillMove(toWindow new: NSWindow?) {
            super.viewWillMove(toWindow: new)
            if new == nil { stop() }
        }

        func stop() {
            observers.forEach(NotificationCenter.default.removeObserver)
            observers.removeAll()
        }
    }
}
#endif
