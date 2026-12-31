import SwiftUI

#if os(iOS)
    import VisionKit

    /// Apple's scanner, which SwiftUI has no part for. It keeps no picture,
    /// and what it reads goes to `seen` alone.
    struct CameraView: UIViewControllerRepresentable {
        /// Which try it is: each is a new one.
        let attempt: Int
        /// Off while something is over it.
        let isRunning: Bool
        /// Every QR code in view, each time that changes. One that holds no
        /// text is empty.
        let seen: ([String]) -> Void
        let started: () -> Void
        /// It didn't start, or can't go on. Another one may.
        let failed: () -> Void

        func makeCoordinator() -> Watcher { Watcher(self) }

        func makeUIViewController(context: Context) -> ScannerHost {
            let host = ScannerHost()
            host.scanner.delegate = context.coordinator
            return host
        }

        func updateUIViewController(_ host: ScannerHost, context: Context) {
            context.coordinator.view = self
            (host.started, host.failed) = (started, failed)
            host.isRunning = isRunning
        }

        static func dismantleUIViewController(_ host: ScannerHost, coordinator: Watcher) {
            host.isRunning = false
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
        let attempt: Int
        let isRunning: Bool
        let seen: ([String]) -> Void
        let started: () -> Void
        let failed: () -> Void

        @Environment(\.standInStarts) private var starts

        var body: some View {
            Rectangle().fill(Paint.stage).task(id: isRunning) {
                if isRunning { starts() ? started() : failed() }
            }
        }
    }

    extension EnvironmentValues {
        /// Whether the next try of the one that stands in comes through.
        @Entry var standInStarts: @MainActor () -> Bool = { true }
    }
#endif
