#if os(macOS)
import ForgeDemo
import ForgeText
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI
@testable import ForgeWire

/// Services and keys in the Mac app's settings.
@MainActor
@Suite(.serialized, .timeLimit(.minutes(2))) struct DeskAccessPages {
    private static let window = Setting(
        name: "desk", screen: CGSize(width: 1_000, height: 1_200), foot: 0, head: 0)

    @Test func settingsListWhatBotsGetAt() async throws {
        let demo = try await Demo()
        let stage = try await Stage(
            DeskSettings(session: demo.session, store: demo.store).environment(\.isDesk, true),
            of: demo.session, Self.window)
        try await until { demo.store.shelf.servers.value != nil && demo.store.shelf.secrets.value != nil }
        try await stage.settle()
        let heard = try await stage.heard().map(\.label)
        for words in ["Connect…", "Disconnect…", "Set…", "Change…"] {
            #expect(heard.filter { $0 == words }.count == 1, "\(words)")
        }
        #expect(heard.contains { $0.contains("Failed last time: it stopped") })
        try stage.picture().keep("desk-access")
    }

    @Test func aKeyIsTypedAndNeverHeard() async throws {
        let demo = try await Demo()
        try await until { demo.store.isConnected }
        demo.store.show([.servers, .secrets])
        try await until { demo.store.shelf.servers.value != nil && demo.store.shelf.secrets.value != nil }
        var server = try #require(demo.store.shelf.servers.value?.first { $0.id == "weather" })
        server.connected = false
        let door = try #require(demo.store.door(to: server))
        let connect = try await Stage(
            DeskConnect(door: door) {}.environment(\.isDesk, true), of: demo.session, Self.window)
        try await connect.settle()
        #expect(try await connect.heard().contains { $0.label == "WEATHER_KEY" })
        try connect.picture().keep("desk-connect")

        let secret = try #require(demo.store.shelf.secrets.value?.first)
        let change = try await Stage(
            DeskSecret(store: demo.store, secret: secret) {}.environment(\.isDesk, true),
            of: demo.session, Self.window)
        try await change.settle()
        #expect(try await change.heard().contains { $0.label == "Delete…" })
        try change.picture().keep("desk-secret")
    }

    @Test func aSignInSaysWhere() async throws {
        // Nobody signs in.
        let demo = try await Demo(link: DemoLink { try await Task.sleep(for: .seconds(600)) })
        demo.store.show([.servers])
        try await until { demo.store.shelf.servers.value != nil }
        let server = try #require(demo.store.shelf.servers.value?.first { $0.id == "calendar" })
        let door = try #require(demo.store.door(to: server))
        let stage = try await Stage(
            DeskConnect(door: door) {}.environment(\.isDesk, true), of: demo.session, Self.window)
        try await until { if case .signIn = door.stage { true } else { false } }
        try await stage.settle()
        #expect(try await stage.heard().contains { $0.label.contains("sign in at calendar.example") })
        try stage.picture().keep("desk-sign-in")
    }
}
#endif
