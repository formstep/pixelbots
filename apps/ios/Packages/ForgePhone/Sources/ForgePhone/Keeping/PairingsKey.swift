import ForgeLink
import ForgeWire
import Foundation

/// The answer key of a pairing: it signs your answers to that Mac, each once
/// Face ID or Touch ID knew you (docs/spec-ios.md §6.8).
struct PairingsKey: AnswerKey {
    /// The hash of the Mac's own key.
    let mac: Data
    let name: KeyName
    /// What stood for the faces it was made for.
    let faces: Data?
    let vault: any Vault
    /// Told once iOS doesn't find the key, or finds it of no use.
    let gone: @Sendable () async -> Void

    func sign(_ answer: ToSign) async throws(SigningEnd) -> Data {
        guard let message = Self.message(answer, to: mac) else { throw .failed }
        let isGone: Bool
        switch await signed(message) {
        case .success(let signature?): return signature
        case .success(nil): isGone = true
        case .failure(.cancelled): throw .cancelled
        case .failure(.notNow): throw .failed
        case .failure(.notYou):
            guard hasOtherFaces else { throw .cancelled }
            isGone = true
        case .failure(.refused): isGone = hasOtherFaces
        }
        guard isGone else { throw .failed }
        await gone()
        throw .gone
    }

    /// iOS doesn't say that a key is of no use any more: it refuses it as it
    /// refuses a stranger. That the faces are others since tells them apart,
    /// as the key is only for those it was made with.
    private var hasOtherFaces: Bool {
        guard let faces else { return false }
        return vault.faces() != faces
    }

    /// Face ID keeps the thread waiting that asks, so it's none of the app's
    /// few.
    private func signed(_ message: Data) async -> Result<Data?, NotSigned> {
        await withCheckedContinuation { continuation in
            DispatchQueue.global(qos: .userInitiated).async {
                do throws(NotSigned) {
                    continuation.resume(returning: .success(try vault.signAnswer(message, with: name)))
                } catch {
                    continuation.resume(returning: .failure(error))
                }
            }
        }
    }

    /// None for an ask no Mac sends.
    static func message(_ its: ToSign, to mac: Data) -> Data? {
        let answer: PhoneAnswer
        switch its.answer {
        case .once: answer = .once
        case .deny: answer = .deny
        }
        guard let ask = UInt64(exactly: its.ask), let shown = Data(hex: its.shown) else { return nil }
        return try? answerMessage(
            mac: mac, factory: its.factory, approval: ask, answer: answer, shown: shown,
            requestId: its.requestId.uuidString)
    }
}
