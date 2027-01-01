import Foundation

/// The Forge that comes with the app: `forge` and `forged` in its Helpers
/// folder (`apps/mac/scripts/build.sh` puts them there).
enum Engine {
    private static let forge = Bundle.main.bundleURL.appending(path: "Contents/Helpers/forge")

    /// Starts forged as `forge daemon start` does, which makes it a login
    /// item the first time. None in an app that was built without it.
    static var start: (@Sendable () async -> String?)? {
        guard FileManager.default.isExecutableFile(atPath: forge.path) else { return nil }
        return { await run(["daemon", "start"]) }
    }

    /// Gives what it said, if it failed.
    private static func run(_ arguments: [String]) async -> String? {
        await withCheckedContinuation { done in
            let process = Process()
            let said = Pipe()
            process.executableURL = forge
            process.arguments = arguments
            process.standardOutput = FileHandle.nullDevice
            process.standardInput = FileHandle.nullDevice
            process.standardError = said
            process.terminationHandler = { process in
                // It says a few lines at most, so they fit in the pipe.
                let words = String(decoding: said.fileHandleForReading.availableData, as: UTF8.self)
                let why = words.trimmingCharacters(in: .whitespacesAndNewlines)
                done.resume(
                    returning: process.terminationStatus == 0 ? nil : why.isEmpty ? "Pixelbots didn't start." : why)
            }
            do { try process.run() } catch {
                done.resume(returning: "Pixelbots didn't start: \(error.localizedDescription)")
            }
        }
    }
}
