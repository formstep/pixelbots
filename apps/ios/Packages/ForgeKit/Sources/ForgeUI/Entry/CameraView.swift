import SwiftUI

#if os(iOS)
    import VisionKit

    /// Apple's scanner, which SwiftUI has no part for. It keeps no picture,
    /// and what it reads goes to `seen` alone.
    struct CameraView: UIViewControllerRepresentable {
        let isLooking: Bool
        /// Every QR code in view, each time that changes. One that holds no
        /// text is empty.
        let seen: ([String]) -> Void
        /// It can't go on.
        let failed: () -> Void

        func makeCoordinator() -> Watcher { Watcher(self) }

        func makeUIViewController(context: Context) -> DataScannerViewController {
            // The code has small modules, and another may be in view with it.
            let scanner = DataScannerViewController(
                recognizedDataTypes: [.barcode(symbologies: [.qr])], qualityLevel: .accurate,
                recognizesMultipleItems: true, isHighFrameRateTrackingEnabled: false,
                isGuidanceEnabled: false, isHighlightingEnabled: false)
            scanner.delegate = context.coordinator
            return scanner
        }

        func updateUIViewController(_ scanner: DataScannerViewController, context: Context) {
            context.coordinator.view = self
            guard isLooking != scanner.isScanning else { return }
            guard isLooking else { return scanner.stopScanning() }
            do {
                try scanner.startScanning()
            } catch {
                // Not while the view is being updated.
                Task { failed() }
            }
        }

        static func dismantleUIViewController(
            _ scanner: DataScannerViewController, coordinator: Watcher
        ) {
            scanner.stopScanning()
        }

        @MainActor
        final class Watcher: DataScannerViewControllerDelegate {
            var view: CameraView

            init(_ view: CameraView) { self.view = view }

            func dataScanner(
                _ scanner: DataScannerViewController, didAdd added: [RecognizedItem],
                allItems: [RecognizedItem]
            ) {
                see(allItems)
            }

            func dataScanner(
                _ scanner: DataScannerViewController, didUpdate updated: [RecognizedItem],
                allItems: [RecognizedItem]
            ) {
                see(allItems)
            }

            func dataScanner(
                _ scanner: DataScannerViewController, didRemove removed: [RecognizedItem],
                allItems: [RecognizedItem]
            ) {
                see(allItems)
            }

            func dataScanner(
                _ scanner: DataScannerViewController,
                becameUnavailableWithError error: DataScannerViewController.ScanningUnavailable
            ) {
                view.failed()
            }

            private func see(_ items: [RecognizedItem]) {
                view.seen(
                    items.compactMap { item in
                        guard case .barcode(let code) = item else { return nil }
                        return code.payloadStringValue ?? ""
                    })
            }
        }
    }
#else
    /// Stands in its place in the pictures drawn on a Mac.
    struct CameraView: View {
        let isLooking: Bool
        let seen: ([String]) -> Void
        let failed: () -> Void

        var body: some View { Rectangle().fill(Paint.stage) }
    }
#endif
