#if os(iOS)
    import UIKit
    import VisionKit

    /// Holds Apple's scanner and starts it only once it's on the screen:
    /// before that, a start fails.
    final class ScannerHost: UIViewController {
        // The code has small modules, and another may be in view with it.
        let scanner = DataScannerViewController(
            recognizedDataTypes: [.barcode(symbologies: [.qr])], qualityLevel: .accurate,
            recognizesMultipleItems: true, isHighFrameRateTrackingEnabled: false,
            isGuidanceEnabled: false, isHighlightingEnabled: false)
        var started: () -> Void = {}
        var failed: () -> Void = {}
        var isRunning = false { didSet { follow() } }
        private var isOnScreen = false { didSet { follow() } }

        override func viewDidLoad() {
            super.viewDidLoad()
            addChild(scanner)
            scanner.view.frame = view.bounds
            scanner.view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
            view.addSubview(scanner.view)
            scanner.didMove(toParent: self)
        }

        override func viewDidAppear(_ animated: Bool) {
            super.viewDidAppear(animated)
            isOnScreen = true
        }

        override func viewDidDisappear(_ animated: Bool) {
            super.viewDidDisappear(animated)
            isOnScreen = false
        }

        private func follow() {
            let runs = isRunning && isOnScreen
            guard runs != scanner.isScanning else { return }
            guard runs else { return scanner.stopScanning() }
            let said: () -> Void
            do {
                try scanner.startScanning()
                said = started
            } catch {
                said = failed
            }
            // Not while a view is being updated.
            Task { said() }
        }
    }
#endif
