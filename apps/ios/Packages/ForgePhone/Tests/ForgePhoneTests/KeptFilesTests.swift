import Foundation
import LocalAuthentication
import Testing

@testable import ForgePhone

/// What's kept of a Mac outside the Keychain, and when it goes
/// (docs/spec-ios.md §9.2, §9.4).
@Suite final class KeptFilesTests {
    private let folder = FileManager.default.temporaryDirectory
        .appending(path: "forge-kept-\(UUID().uuidString)", directoryHint: .isDirectory)

    deinit { try? FileManager.default.removeItem(at: folder) }

    private var names: [String] {
        get throws { try FileManager.default.contentsOfDirectory(atPath: folder.path).sorted() }
    }

    /// Also those of a build before, which were named by the Mac's place.
    @Test func onlyWhatsOfAPairingGoes() throws {
        let kept = KeptFiles(folder: folder)
        #expect(throws: Never.self) { try kept.delete(but: nil) }
        for name in [String(repeating: "a1", count: 16), String(repeating: "b2", count: 32)] {
            try FileManager.default.createDirectory(
                at: folder.appending(path: name), withIntermediateDirectories: true)
        }
        // What the app itself has there.
        let others = ["installed", "a1", "seal"]
        for name in others { try Data().write(to: folder.appending(path: name)) }
        try kept.delete(but: nil)
        #expect(try names == others.sorted())
    }

    /// Whatever else is wrong with Face ID, the lock holds.
    @Test func onlyAPhoneWithoutAPasscodeOpensWithoutOne() {
        func canTell(_ code: LAError.Code) -> Bool {
            PhoneOwner.canTell(can: false, NSError(domain: LAErrorDomain, code: code.rawValue))
        }
        #expect(PhoneOwner.canTell(can: true, nil))
        #expect(!canTell(.passcodeNotSet))
        for code in [
            LAError.Code.biometryLockout, .biometryNotEnrolled, .biometryNotAvailable,
            .notInteractive, .systemCancel, .userCancel, .authenticationFailed, .invalidContext,
        ] {
            #expect(canTell(code), "\(code.rawValue)")
        }
        #expect(PhoneOwner.canTell(can: false, nil))
        // The same number of somebody else's.
        let other = NSError(domain: "other", code: LAError.passcodeNotSet.rawValue)
        #expect(PhoneOwner.canTell(can: false, other))
    }
}
