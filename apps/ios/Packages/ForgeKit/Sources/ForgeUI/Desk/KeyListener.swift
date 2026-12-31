#if os(macOS)
import AppKit
import SwiftUI

/// Hears the keys pressed in its window, or in a dialog over that, before
/// what has the cursor does.
struct KeyListener: NSViewRepresentable {
    /// Whether it took the key. One it didn't goes on to the window it was
    /// pressed in.
    let takes: (NSEvent, NSWindow) -> Bool

    func makeNSView(context: Context) -> Listener { Listener() }
    func updateNSView(_ view: Listener, context: Context) { view.takes = takes }

    final class Listener: NSView {
        var takes: (NSEvent, NSWindow) -> Bool = { _, _ in false }
        private var monitor: Any?

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            stop()
            guard window != nil else { return }
            monitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
                guard let self, let window, let pressedIn = event.window,
                    pressedIn === window || pressedIn.sheetParent === window, takes(event, pressedIn)
                else { return event }
                return nil
            }
        }

        override func viewWillMove(toWindow new: NSWindow?) {
            super.viewWillMove(toWindow: new)
            if new == nil { stop() }
        }

        private func stop() {
            if let monitor { NSEvent.removeMonitor(monitor) }
            monitor = nil
        }
    }
}
#endif
