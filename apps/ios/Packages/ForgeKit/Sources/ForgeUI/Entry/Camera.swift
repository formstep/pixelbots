#if os(iOS)
    import AVFoundation
    import VisionKit
#endif

/// Whether the scanner may look through the camera, and can.
enum Camera {
    /// iOS asks you.
    case asking
    case on
    /// You said no. iOS's Settings put it right.
    case refused
    /// There's none, it's restricted, or it doesn't start.
    case missing

    /// What's said under the finder.
    var words: String {
        switch self {
        case .asking, .on: "Point the camera at the code in your terminal."
        case .refused: "Forge may not use the camera. Paste the code, or allow the camera in Settings."
        case .missing: "Forge can't use the camera."
        }
    }

    var hasPicture: Bool {
        switch self {
        case .asking, .on: true
        case .refused, .missing: false
        }
    }

    #if os(iOS)
        @MainActor static var now: Camera {
            guard DataScannerViewController.isSupported else { return .missing }
            return switch AVCaptureDevice.authorizationStatus(for: .video) {
            case .notDetermined: .asking
            case .denied: .refused
            case .authorized where DataScannerViewController.isAvailable: .on
            case .authorized, .restricted: .missing
            @unknown default: .missing
            }
        }

        /// iOS's own question. It comes once.
        static func ask() async { _ = await AVCaptureDevice.requestAccess(for: .video) }
    #else
        /// The package's tests on a Mac look through none.
        @MainActor static var now: Camera { .missing }

        static func ask() async {}
    #endif
}
