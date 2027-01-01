import ForgeLink
import ForgeWire
import Foundation
import Testing

@testable import ForgePhone
@testable import ForgeStore

/// Milestone I9 with R9 (docs/spec-ios.md §14): your answers, through the
/// relay, to a real forged.
extension LiveTests {
    @MainActor
    @Test func asksAreAnsweredThroughTheRelay() async throws {
        let studio = try #require(Studio.here)
        let folder = FileManager.default.temporaryDirectory
            .appending(path: "forge-live-\(UUID().uuidString)", directoryHint: .isDirectory)
        defer { try? FileManager.default.removeItem(at: folder) }
        let vault = FakeVault()
        let kept = try await paired(with: studio, vault, in: folder)
        let session = Session(link: kept.link, clock: .phone)
        session.start()
        defer { session.end() }
        try await until("a factory") { session.shown?.asks.value != nil }
        let store = try #require(session.shown)
        store.show([.asks])
        let answers = store.answers
        #expect(answers.way == .all)

        // A command runs by the phone's yes, and not by its no.
        for (file, answer) in [("yes", PhoneAnswers.Given.once), ("no", .deny)] {
            let ask = try await asked("run `touch \(file).txt`", of: store) { ask in
                if case .permission = ask { true } else { false }
            }
            let before = told(in: store)
            await answers.give(answer, to: ask, in: store)
            #expect(answers.standing(of: ask.id, in: store) == .init(), "\(file)")
            try await until("the bot goes on after \(file)") { told(in: store) > before }
        }
        let made = { (file: String) in
            FileManager.default.fileExists(atPath: "\(studio.code)/\(file).txt")
        }
        #expect(made("yes") && !made("no"))

        // The bot goes on with your choice, and with your words.
        for (answer, words) in [(PhoneAnswers.Given.choice(2), "outline"), (.words("no button"), "no button")] {
            let ask = try await asked("ask me", of: store) { ask in
                if case .question = ask { true } else { false }
            }
            await answers.give(answer, to: ask, in: store)
            try await says(words, in: store)
        }
        #expect(answers.taken == 4 && answers.refused == 0)

        // A signature by another key opens nothing.
        let ask = try await asked("run `touch later.txt`", of: store) { ask in
            if case .permission = ask { true } else { false }
        }
        let keys = vault.state.withLock(\.keys)
        vault.state.withLock { state in
            for name in state.keys.keys { state.keys[name] = SoftwareSigner() }
        }
        await answers.give(.once, to: ask, in: store)
        #expect(answers.standing(of: ask.id, in: store).problem == PhoneAnswers.notAccepted)
        vault.state.withLock { $0.keys = keys }

        // Turned off on the Mac, no signature is taken, and the app says so.
        #expect(try await studio.forge("phone", "answers", "off").ended())
        await answers.give(.once, to: ask, in: store)
        #expect(answers.way == .off(mac: kept.name))
        #expect(store.asks.value?.contains { $0.id == ask.id } == true)
        #expect(!made("later") && !made("no"))
        #expect(try await studio.forge("phone", "answers", "on").ended())
        #expect(try await studio.forge("phone", "remove", "\(kept.number)").ended())
    }

    @MainActor
    private func paired(with studio: Studio, _ vault: FakeVault, in folder: URL) async throws -> KeptMac {
        let mac = try studio.forge("phone", "pair", "--relay", studio.relay)
        let keeps = URL(filePath: studio.home).appending(path: "secrets/phone/relay-pass")
        if !FileManager.default.fileExists(atPath: keeps.path) { try mac.type(studio.pass) }
        let text = try await mac.firstLine() + "\n"
        let keeper = PhoneKeeper(
            client: "forge-ios/test", open: { try Pairings(in: vault, folder: folder) }
        ) { Pairer($0, name: "Answering phone", client: "forge-ios/test") }
        try await keeper.pairSoon(with: text) { _ in
            _ = try? await mac.says(until: "[y/N] ")
            try? mac.type("y")
        }
        return try #require(try await keeper.current())
    }

    /// The ask that comes of these words to a bot.
    @MainActor
    private func asked(
        _ words: String, of store: FactoryStore, _ isIt: @escaping (Ask) -> Bool
    ) async throws -> ApprovalInfo {
        let before = Set((store.asks.value ?? []).map(\.id))
        guard case .posted = await store.send("@backend-developer \(words)", to: .lead) else {
            throw LinkError.unreadable
        }
        let ask = { store.asks.value?.first { !before.contains($0.id) && isIt($0.ask) } }
        try await until(words) { ask() != nil }
        return try #require(ask())
    }

    /// How often the bot said what came of a command.
    @MainActor
    private func told(in store: FactoryStore) -> Int {
        store.chat(.lead).messages.count {
            $0.author == "backend-developer" && $0.text.contains("I was told: ")
        }
    }

    @MainActor
    private func says(_ words: String, in store: FactoryStore) async throws {
        try await until("\(words) in the chat") {
            store.chat(.lead).messages.last { $0.author == "backend-developer" }?.text.contains(words) == true
        }
    }

    @MainActor
    private func until(_ what: String, _ isSo: () -> Bool) async throws {
        for _ in 0..<500 where !isSo() { try await Task.sleep(for: .milliseconds(20)) }
        try #require(isSo(), "\(what)")
    }
}
