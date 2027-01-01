import ForgeLink
import ForgeWire
import Foundation
import Observation

/// Connects a service your bots use: what it needs is typed, or you sign in
/// on its own page, and forged keeps it on this Mac.
@MainActor @Observable
public final class ServerDoor: Identifiable {
    public enum Stage: Hashable, Sendable {
        /// What it needs, by name, and why the last try didn't work.
        case needs([String], why: String?)
        case starting
        /// Until you've signed in there.
        case signIn(URL)
        case connected
        case failed(String)
    }

    public let server: ServerInfo
    public private(set) var stage: Stage
    @ObservationIgnored private let link: any DeskLink
    @ObservationIgnored private let factory: String
    @ObservationIgnored private var work: Task<Void, Never>?
    /// Counts the tries, as `PhoneDoor` does.
    @ObservationIgnored private var turn = 0

    init(_ server: ServerInfo, _ link: any DeskLink, factory: String) {
        (self.server, self.link, self.factory) = (server, link, factory)
        stage = Self.names(server).isEmpty ? .starting : .needs(Self.names(server), why: nil)
    }

    /// What's typed for it, by the names forged takes them by.
    private static func names(_ server: ServerInfo) -> [String] {
        switch server.connect {
        case .token: ["token"]
        case .values(let names): names
        case .signIn, .nothing, .other: []
        }
    }

    /// Starts one that needs nothing typed.
    public func begin() { if stage == .starting, work == nil { connect() } }

    /// `values` go to forged and are kept nowhere here.
    public func connect(_ values: [String: String] = [:]) {
        turn += 1
        stage = .starting
        let params = ConnectParams(factory: factory, server: server.id, values: values)
        work = Task { [turn] in await self.go(params, turn) }
    }

    private func go(_ params: ConnectParams, _ mine: Int) async {
        do {
            let reply: Connecting = try await link.call(.serverConnect, params)
            if let page = reply.signIn {
                guard mine == turn else { return }
                guard let page = Self.page(page) else {
                    stage = .failed("Its sign-in page isn't one Pixelbots opens: it has to begin with https://.")
                    return
                }
                stage = .signIn(page)
                let its = ServerParams(factory: factory, server: server.id)
                _ = try await link.call(.serverConnectWait, Wire.encode(its))
            }
            if mine == turn { stage = .connected }
        } catch {
            guard mine == turn else { return }
            let why = FactoryStore.words(for: error) ?? FactoryStore.notReached
            let names = Self.names(server)
            stage = names.isEmpty ? .failed(why) : .needs(names, why: why)
        }
    }

    /// A service says which page it is, so only a web page is opened: over
    /// https, or on this Mac itself.
    static func page(_ said: String) -> URL? {
        guard let url = URL(string: said), let host = url.host(), !host.isEmpty, url.user() == nil else {
            return nil
        }
        let isHere = ["127.0.0.1", "localhost", "::1"].contains(host)
        return url.scheme == "https" || url.scheme == "http" && isHere ? url : nil
    }

    /// Closes it: what comes after changes nothing here.
    public func cancel() { turn += 1 }

    func settled() async { await work?.value }
}

extension FactoryStore {
    /// None where the forged isn't beside the app.
    public func door(to server: ServerInfo) -> ServerDoor? {
        (link as? any DeskLink).map { ServerDoor(server, $0, factory: id) }
    }

    // Each gives what to say if it didn't work.

    public func disconnect(server: String) async -> String? {
        await change(.serverDisconnect, ServerParams(factory: id, server: server), then: .servers)
    }

    public func set(secret name: String, to value: String) async -> String? {
        await change(
            .secretSet, SecretSetParams(factory: id, name: name, value: value), then: .secrets)
    }

    public func delete(secret name: String) async -> String? {
        await change(.secretDelete, SecretParams(factory: id, name: name), then: .secrets)
    }
}
