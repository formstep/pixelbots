import Foundation
import LocalAuthentication
import Testing

@testable import ForgePhone

/// What's kept of a Mac outside the Keychain, and when it goes
/// (docs/spec-ios.md §9.2, §9.4).
@Suite final class KeptFilesTests {
    private let folder = FileManager.default.temporaryDirectory
        .appending(path: "forge-kept-\(UUID().uuidString)", directoryHint: .isDirectory)
    private let studio = Data(repeating: 0xa1, count: 16)
    private let laptop = Data(repeating: 0xb2, count: 16)

    deinit { try? FileManager.default.removeItem(at: folder) }

    private var names: [String] {
        get throws { try FileManager.default.contentsOfDirectory(atPath: folder.path).sorted() }
    }

    @Test func eachPairingHasItsOwnAndOnlyOthersGo() throws {
        let kept = KeptFiles(folder: folder)
        #expect(throws: Never.self) { try kept.delete(but: nil) }
        let its = kept.folder(at: studio)
        try Data("x".utf8).write(to: its.appending(path: "a"))
        _ = kept.folder(at: laptop)
        // What the app itself has there.
        try Data().write(to: folder.appending(path: "installed"))
        #expect(try names.count == 3)
        try kept.delete(but: studio)
        #expect(try names == [studio.hex, "installed"].sorted())
        #expect(kept.folder(at: studio) == its)
        #expect(FileManager.default.fileExists(atPath: its.appending(path: "a").path))
        try kept.delete(but: nil)
        #expect(try names == ["installed"])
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
