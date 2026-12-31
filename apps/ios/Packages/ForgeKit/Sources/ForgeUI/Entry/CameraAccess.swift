#if os(iOS)
    import AVFoundation
    import VisionKit
#endif

/// What iOS says of the camera at this moment.
enum CameraAccess {
    case notAsked, refused
    /// There's none that scans, or it's restricted.
    case none
    /// You allowed it, and it can't be used now: just after you did, while
    /// the app isn't in front, or while something else has it.
    case away
    case ready
}

/// Where the scanner asks for the camera. A test has one of its own.
struct CameraDoor {
    var access: @MainActor () -> CameraAccess
    /// iOS's own question. It comes once.
    var ask: @MainActor () async -> Void

    #if os(iOS)
        static let system = CameraDoor {
            guard DataScannerViewController.isSupported else { return .none }
            return switch AVCaptureDevice.authorizationStatus(for: .video) {
            case .notDetermined: .notAsked
            case .denied: .refused
            case .authorized: DataScannerViewController.isAvailable ? .ready : .away
            case .restricted: .none
            @unknown default: .none
            }
        } ask: {
            _ = await AVCaptureDevice.requestAccess(for: .video)
        }
    #else
        /// The package's tests on a Mac look through none.
        static let system = CameraDoor { .none } ask: {}
    #endif
}
