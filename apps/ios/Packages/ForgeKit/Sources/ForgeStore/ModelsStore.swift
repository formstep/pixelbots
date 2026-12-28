import ForgeLink
import ForgeWire
import Foundation
import Observation

/// A short-lived editor pinned to one factory. Reads never post; writes are
/// never queued or retried. Losing a connection invalidates every pending reply.
@MainActor @Observable
public final class ModelsStore {
    public let factory: String
    public private(set) var current: ModelSetting?
    public private(set) var draft: ModelSetting?
    public private(set) var confirmed = false
    public private(set) var connected: Bool

    private enum Phase: Equatable {
        case idle, loading, ready, saving, unsupported, closed
        case readFailed(String), saveFailed(String)
    }
    private var phase = Phase.idle
    private var generation = UUID()
    @ObservationIgnored private let link: any Link

    init(factory: String, link: any Link, connected: Bool) {
        self.factory = factory
        self.link = link
        self.connected = connected
    }

    public var loading: Bool { phase == .loading }
    public var saving: Bool { phase == .saving }
    public var unsupported: Bool { phase == .unsupported }
    public var failure: String? {
        switch phase {
        case .readFailed(let words), .saveFailed(let words): words
        default: nil
        }
    }
    public var saveFailed: Bool {
        if case .saveFailed = phase { true } else { false }
    }
    public var canEdit: Bool { connected && phase == .ready }
    public var canSave: Bool { canEdit && draft != nil && draft != current }

    public func choose(_ provider: ModelSetting.Provider) {
        guard canEdit, draft?.provider != provider else { return }
        draft = .selected(provider, provider.models[0])
    }

    public func chooseModel(_ model: String) {
        guard canEdit, let provider = draft?.provider,
            provider.models.contains(model) || current == .selected(provider, model)
        else { return }
        draft = .selected(provider, model)
    }

    public func restoreDefaults() {
        guard canEdit else { return }
        draft = .defaults
    }

    func connection(_ connected: Bool) {
        guard self.connected != connected else { return }
        self.connected = connected
        generation = UUID()
        guard phase != .closed else { return }
        phase = .idle
        if connected { Task { await reload() } }
    }

    public func close() {
        phase = .closed
        generation = UUID()
    }

    public func reload() async {
        guard connected, phase != .closed, !saving else { return }
        generation = UUID()
        let ticket = generation
        phase = .loading
        do {
            let preview: PostPreview = try await link.call(
                .channelPreview, PostParams(factory: factory, channel: "all", text: ":model"))
            guard valid(ticket) else { return }
            guard let setting = Self.setting(preview) else {
                phase = .unsupported
                return
            }
            current = setting
            if draft == nil { draft = setting }
            phase = .ready
        } catch {
            guard valid(ticket) else { return }
            phase = .readFailed(Self.words(error))
        }
    }

    public func save() async {
        guard canSave, let draft else { return }
        generation = UUID()
        let ticket = generation
        phase = .saving
        confirmed = false
        do {
            let result: PostResult = try await link.call(
                .channelPost,
                PostParams(factory: factory, channel: "all", text: draft.command, requestId: UUID()))
            guard valid(ticket) else { return }
            guard result.runs.isEmpty else { throw LinkError.unreadable }
            let preview: PostPreview = try await link.call(
                .channelPreview, PostParams(factory: factory, channel: "all", text: ":model"))
            guard valid(ticket) else { return }
            guard let setting = Self.setting(preview) else {
                phase = .unsupported
                return
            }
            current = setting
            guard setting == draft else {
                phase = .saveFailed(Self.unconfirmed)
                return
            }
            phase = .ready
            confirmed = true
        } catch {
            guard valid(ticket) else { return }
            if case LinkError.refused(let refusal) = error {
                phase = .saveFailed(refusal.message)
            } else {
                phase = .saveFailed(Self.unconfirmed)
            }
        }
    }

    private static let unconfirmed = "Save wasn't confirmed. Reload the setting before trying again."

    private static func setting(_ preview: PostPreview) -> ModelSetting? {
        guard preview.channel == "all", preview.runs.isEmpty else { return nil }
        return ModelSetting(note: preview.note)
    }

    private func valid(_ ticket: UUID) -> Bool {
        ticket == generation && connected && phase != .closed && !Task.isCancelled
    }

    private static func words(_ error: any Error) -> String {
        switch error {
        case LinkError.refused(let refusal): refusal.message
        case LinkError.unreadable: "This app can't read what your Mac answered."
        default: "Your Mac didn't answer."
        }
    }
}
