#if os(macOS)
import ForgeDemo
import ForgeText
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

/// The Mac app before anything is there: no forged, no factory, no bots.
@MainActor
@Suite(.serialized, .timeLimit(.minutes(2))) struct DeskFirstPages {
    private static let window = Setting(
        name: "desk", screen: CGSize(width: 1_000, height: 740), foot: 0, head: 0)
    private let none = Session(link: DemoLink(), clock: .demo())

    @Test func aFactoryIsMadeHere() async throws {
        let stage = try await Stage(
            DeskFirst(session: none).environment(\.chooseForge) {}, of: none, Self.window)
        let heard = try await stage.heard().map(\.label)
        for words in ["Make it", "Choose…", "Change…", "Another Forge"] { #expect(heard.contains(words)) }
        #expect(heard.contains { $0.contains("~/factories/my-factory") })
        try stage.picture().keep("desk-first")
    }

    @Test func forgeIsStartedHere() async throws {
        let stage = try await Stage(
            DeskAsleep(session: none).environment(\.startForge) { "forged didn't come up" }, of: none,
            Self.window)
        try stage.picture().keep("desk-asleep")
        try #require(try await stage.heard().first { $0.label == "Start Forge" }).press()
        try await stage.settle()
        #expect(try await stage.heard().contains { $0.label.contains("forged didn't come up") })
        // Without a forged of its own it says how else.
        let bare = try await Stage(DeskAsleep(session: none), of: none, Self.window)
        #expect(try await bare.heard().contains { $0.label.contains("in a terminal") })
        #expect(try await !bare.heard().contains { $0.label == "Start Forge" })
    }

    @Test func theFirstBotsArePicked() async throws {
        let demo = try await Demo()
        let first = try #require(demo.store.firstBots())
        let stage = try await Stage(
            DeskFirstBots(first: first) {}.environment(\.isDesk, true), of: demo.session, Self.window)
        try await until { first.stage == .asks(folder: "~/code/shop") }
        try await stage.settle()
        try stage.picture().keep("desk-first-asks")
        try #require(try await stage.heard().first { $0.label == "Yes, look" }).press()
        try await until { if case .helps = first.stage { true } else { false } }
        try await stage.settle()
        #expect(try await stage.heard().contains { $0.label.contains("a Rust project") })
        try stage.picture().keep("desk-first-helps")
        first.suggestBots()
        try await until { first.stage == .picks }
        try await stage.settle()
        #expect(try await stage.heard().contains { $0.label == "Add 2 bots" })
        try stage.picture().keep("desk-first-picks")
    }

    /// Everything it would write is there, and only once you've seen its end
    /// can it be added.
    @Test func aTemplateIsReadBeforeItsAdded() async throws {
        let demo = try await Demo()
        let installing = try #require(demo.store.installing("https://git.example/mira/bots"))
        let stage = try await Stage(
            DeskTemplate(installing: installing) {}.environment(\.isDesk, true), of: demo.session, Self.window)
        try stage.picture().keep("desk-template-asks")
        installing.look()
        try await until { if case .shown = installing.stage { true } else { false } }
        try await stage.settle()
        try stage.picture().keep("desk-template-shown")
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label.contains("web-care 1.2.0") })
        #expect(heard.contains { $0.label.contains("4f2a91c07de85b1c36f9a2d4470be1385c6ea912") })
        #expect(heard.filter { $0.label.hasPrefix("An earlier bot of this name") }.map(\.label) == [
            "An earlier bot of this name left 3 memories, which go when you add this one.",
        ])
        #expect(heard.contains { $0.label.contains("Scroll to the end") })
        try heard.first { $0.label == "Add it" }?.press()
        try await stage.settle()
        if case .shown = installing.stage {} else { Issue.record("it was added unread") }
        let less = try await Stage(
            DeskRules(bot: "Speed", rules: "mode = \"standard\"") { _ in nil }.environment(\.isDesk, true),
            of: demo.session, Self.window)
        try less.picture().keep("desk-template-less")
    }

    @Test func filesAreBroughtBackAndForgeLooksItselfOver() async throws {
        let demo = try await Demo()
        let store = demo.store
        let back = try await Stage(
            DeskPutBack(session: demo.session, store: store) {}.environment(\.isDesk, true),
            of: demo.session, Self.window)
        try await until { store.shelf.snapshots.value != nil }
        try await back.settle()
        let heard = try await back.heard().map(\.label)
        #expect(heard.filter { $0 == "Bring back" }.count == 1, "the other is back already")
        try back.picture().keep("desk-back")
        let about = try await Stage(
            DeskAbout(session: demo.session, store: store) {}.environment(\.isDesk, true),
            of: demo.session, Self.window)
        try await until { store.shelf.checks.value != nil && store.shelf.status.value != nil }
        try await about.settle()
        #expect(CheckRows.inOrder(store.shelf.checks.value ?? []).first?.name == "launchd")
        try about.picture().keep("desk-about")
    }
}
#endif
