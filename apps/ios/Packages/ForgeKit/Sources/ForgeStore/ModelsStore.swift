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
        case readFailed(String)
    }
    // A write's outcome survives connection and read phases until a supported
    // preview establishes the setting. A read must never retry that write.
    private var writeFailure: String?
    private var phase = Phase.idle
    private var generation = UUID()
    @ObservationIgnored private let link: any Link

    @ObservationIgnored private let writes: Writes

    init(factory: String, link: any Link, connected: Bool, writes: Writes = Writes()) {
        self.factory = factory
        self.link = link
        self.connected = connected
        self.writes = writes
    }

    public var loading: Bool { phase == .loading }
    public var saving: Bool { phase == .saving }
    public var unsupported: Bool { phase == .unsupported }
    public var failure: String? {
        if let writeFailure { return writeFailure }
        if case .readFailed(let words) = phase { return words }
        return nil
    }
    public var saveFailed: Bool { writeFailure != nil }
    public var canEdit: Bool { connected && phase == .ready && !saveFailed }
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

    /// Those to choose from, the one that's set among them.
    public func models(of provider: ModelSetting.Provider) -> [String] {
        guard case .selected(provider, let model) = current, !provider.models.contains(model) else {
            return provider.models
        }
        return provider.models + [model]
    }

    /// Sets it at once.
    public func choose(_ setting: ModelSetting) async {
        guard canEdit else { return }
        if let provider = setting.provider, let model = setting.model {
            choose(provider)
            chooseModel(model)
        } else {
            restoreDefaults()
        }
        guard draft == setting else { return }
        await save()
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
        if saving { writeFailure = Self.unconfirmed }
        confirmed = false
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
            if draft == nil || (draft == current && !saveFailed) { draft = setting }
            current = setting
            writeFailure = nil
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
            let params = PostParams(
                factory: factory, channel: "all", text: draft.command, requestId: UUID())
            let result: PostResult = try await writes.during {
                try await link.call(.channelPost, params)
            }
            guard valid(ticket) else { return }
            guard result.runs.isEmpty else { throw LinkError.unreadable }
        } catch {
            guard valid(ticket) else { return }
            phase = .ready
            if case LinkError.refused(let refusal) = error {
                writeFailure = refusal.message
            } else {
                writeFailure = Self.unconfirmed
            }
            return
        }
        // The write was accepted. A refusal from this separate read says
        // nothing about whether that write took effect.
        do {
            let preview: PostPreview = try await link.call(
                .channelPreview, PostParams(factory: factory, channel: "all", text: ":model"))
            guard valid(ticket) else { return }
            guard let setting = Self.setting(preview) else {
                writeFailure = Self.unconfirmed
                phase = .unsupported
                return
            }
            current = setting
            guard setting == draft else {
                writeFailure = Self.unconfirmed
                phase = .ready
                return
            }
            phase = .ready
            confirmed = true
        } catch {
            guard valid(ticket) else { return }
            phase = .ready
            writeFailure = Self.unconfirmed
        }
    }

    private static let unconfirmed = "Save wasn't confirmed. Reload the setting before trying again."

    static func setting(_ preview: PostPreview) -> ModelSetting? {
        guard preview.channel == "all", preview.runs.isEmpty else { return nil }
        return ModelSetting(note: preview.note)
    }

    private func valid(_ ticket: UUID) -> Bool {
        ticket == generation && connected && phase != .closed && !Task.isCancelled
    }

    private static func words(_ error: any Error) -> String {
        switch error {
        case LinkError.refused(let refusal): refusal.message
        case LinkError.unreadable: FactoryStore.cantRead
        default: FactoryStore.noAnswer
        }
    }
}

extension FactoryStore {
    /// The same read-only preview as Settings, independent of its edit draft.
    /// Unknown settings and the default make no claim about a provider.
    public func selectedProvider() async -> String? {
        guard isConnected, let preview: PostPreview = try? await link.call(
            .channelPreview, PostParams(factory: id, channel: "all", text: ":model")
        ), !Task.isCancelled, isConnected else { return nil }
        switch ModelsStore.setting(preview)?.provider {
        case .codex: return "Codex"
        case .claude: return "Claude"
        case nil: return nil
        }
    }
}
