import ForgeDemo
import SwiftUI
import Synchronization
import Testing

@testable import ForgeLink
@testable import ForgeStore
@testable import ForgeUI

/// A phone's keys in a test's hands, as the screens ask for them.
private final class StagedKeeper: MacKeeper {
    enum Kept: Sendable {
        /// The Keychain is still being read.
        case waits
        case nothing
        case mac(KeptMac)
        case end(KeysEnd)
    }
    enum Goes: Sendable {
        /// Until you leave, without the digits and with them.
        case connects, asks
        case ends(PairingEnd)
    }

    let kept: Mutex<Kept>
    let goes: Mutex<Goes>
    let refusesToForget = Mutex(false)
    /// What was asked of it besides which Mac it is.
    let asked = Mutex<[String]>([])

    init(_ kept: Kept = .nothing, _ goes: Goes = .asks) {
        self.kept = Mutex(kept)
        self.goes = Mutex(goes)
    }

    func reading(of text: String) -> CodeReading {
        text.hasPrefix("FORGE1:") ? .code : text.hasPrefix("FORGE2:") ? .newer : .none
    }

    func current() async throws(KeysEnd) -> KeptMac? {
        switch kept.withLock(\.self) {
        case .waits:
            while !Task.isCancelled { try? await Task.sleep(for: .milliseconds(20)) }
            return nil
        case .nothing: return nil
        case .mac(let mac): return mac
        case .end(let end): throw end
        }
    }

    func pair(
        with text: String, show: @escaping @Sendable (String) async -> Void
    ) async throws(PairingEnd) {
        asked.withLock { $0.append("pair") }
        let goes = goes.withLock(\.self)
        if case .ends(let end) = goes { throw end }
        if case .asks = goes { await show("482913") }
        while !Task.isCancelled { try? await Task.sleep(for: .milliseconds(20)) }
        throw .left
    }

    struct Refused: Error {}

    func forget() async throws {
        asked.withLock { $0.append("forget") }
        if refusesToForget.withLock(\.self) { throw Refused() }
    }
}

/// The way in on a real Mac, drawn on this one (docs/spec-ios.md §5.1, §5.16,
/// §9.1; apps/ios/DESIGN.md, First run).
@MainActor
@Suite(.serialized, .timeLimit(.minutes(5))) struct EntryScreens {
    /// As under the status bar alone: these screens have no bar.
    private static let settings = [Setting.dark, .light].map { setting in
        setting.with { $0.head = 2 * Stage.statusBar - Stage.bar }
    }
    private static let fine =
        "Encrypted between this phone and your Mac. The relay that carries it can't read it."
    private static let code =
        "FORGE1:AAAQEAYEAUDAOCAJBIFQYDIOB5NHU6GMUSQPIIGZXRRLWZU4HQTVTY47OI6TVYINZPQPBAK2A7WNIEARCIJRIFIWC4MBSGQ3DQOR4HY7MZXXEZ3FFVZGK3DBPEXGK6DBNVYGYZJOO5XXE23FOJZS4ZDFOY"

    /// Only what a `Stage` asks for: none of these screens has a factory.
    private let none = Session(link: DemoLink(), clock: .demo())

    private func entry(_ keeper: StagedKeeper) async throws -> Entry {
        let entry = Entry(keeper, clock: .demo())
        entry.cameToFront()
        if case .waits = keeper.kept.withLock(\.self) { return entry }
        await entry.settled()
        return entry
    }

    private func paired(_ link: StagedLink) -> StagedKeeper {
        StagedKeeper(.mac(KeptMac(name: "studio-mac", number: 1, link: link)))
    }

    private func stage(
        _ entry: Entry, _ setting: Setting, paste: @escaping () -> Void = {}
    ) async throws -> Stage {
        try await Stage(EntryScreen(entry: entry, paste: paste), of: none, setting)
    }

    /// Draws it in dark and light, keeps the pictures, and gives what's heard.
    @discardableResult
    private func draw(_ entry: Entry, _ name: String) async throws -> [Stage.Heard] {
        var heard: [Stage.Heard] = []
        for setting in Self.settings {
            let stage = try await stage(entry, setting)
            heard = try await stage.heard()
            let drawn = try stage.picture()
            try drawn.keep("\(name)-\(setting.name)")
            #expect(drawn.has(.canvas, setting.scheme) && drawn.has(.text, setting.scheme))
            // The last thing stands over the home indicator.
            let end = heard.map(\.frame.maxY).max() ?? 0
            #expect(abs(end - (874 - 34 - Space.xxl)) <= 1, "\(name) ends at \(end)")
        }
        return heard
    }

    private func buttons(_ heard: [Stage.Heard]) -> [String] {
        heard.filter { $0.role == "AXButton" }.map(\.label)
    }

    // MARK: Welcome, and how a pairing failed

    @Test func welcomeHasOneWayIn() async throws {
        let entry = try await entry(StagedKeeper())
        let heard = try await draw(entry, "welcome-paste-only")
        #expect(
            heard.map(\.label) == [
                "Forge", "Your bots, from your phone",
                "On your Mac, run forge phone pair and paste the code it shows.",
                "Paste the code", Self.fine,
            ])
        // The mark's top, as far down as the mockup's.
        #expect(abs(heard[0].frame.minY - (Stage.statusBar + 0.18 * 874)) <= 1)
        var pastes = 0
        let stage = try await stage(entry, .dark) { pastes += 1 }
        try await stage.heard().first { $0.label == "Paste the code" }?.press()
        #expect(pastes == 1)
    }

    nonisolated private static let words: [(PairingEnd, String)] = [
        (.badCode, "That code is used up or wrong. Run forge phone pair again."),
        (.refused, "Pairing was refused on your Mac."),
        (.notConfirmed, "Nobody confirmed on your Mac in time."),
        (.said("the factory\nis being loaded"), "the factory is being loaded"),
        (.ranOut, "The code ran out, or your Mac went away. Run forge phone pair again."),
        (.relayAway("relay.example.org"), "The relay at relay.example.org isn't answering."),
        (.offline, "This phone is offline. Connect it, then paste the code again."),
        (.tooMany, "The relay had too many tries. Wait a minute, then run forge phone pair again."),
        (.noAnswer, "Your Mac didn't answer. Run forge phone pair again."),
        (.unreadable, "This app can't read what your Mac answered. Run forge phone pair again."),
        (
            .faceIDOff,
            "Face ID is off for Forge on this phone. Turn it on in Settings, then paste the code again."
        ),
        (.notKept, "This phone couldn't save the pairing. Run forge phone pair again."),
        (.left, "Pairing stopped because you left the app. Run forge phone pair again."),
    ]

    /// Over the buttons, in exactly the words of the spec's table.
    @Test(arguments: words) func aFailureStandsOverTheButtons(end: PairingEnd, says: String) async throws {
        let entry = try await entry(StagedKeeper(.nothing, .ends(end)))
        entry.pair(with: Self.code)
        await entry.settled()
        let isPictured = [.badCode, .faceIDOff].contains(end)
        let heard = isPictured
            ? try await draw(entry, end == .faceIDOff ? "welcome-face-id-off" : "welcome-failed")
            : try await stage(entry, Self.settings[0]).heard()
        let settings = end == .faceIDOff ? ["Open Settings"] : []
        #expect(
            heard.dropFirst(3).map(\.label) == [says] + settings + ["Paste the code", Self.fine])
    }

    // MARK: Pairing

    @Test func connectingAndTheDigitsAreOneScreen() async throws {
        let keeper = StagedKeeper(.nothing, .connects)
        let entry = try await entry(keeper)
        entry.pair(with: Self.code)
        let connecting = try await draw(entry, "pair-connecting")
        #expect(connecting.map(\.label) == ["Connecting to your Mac", "Cancel"])
        entry.cancel()
        await entry.settled()

        keeper.goes.withLock { $0 = .asks }
        entry.pair(with: Self.code)
        try await until { entry.pairing == .digits("482913") }
        let digits = try await draw(entry, "pair-confirm")
        #expect(
            digits.map(\.label) == [
                "Is this the number on your Mac?", "4 8 2, 9 1 3",
                "Your terminal shows a number too. If they're the same, press y there. If not, press n and pair again.",
                "Waiting for your Mac", "Cancel",
            ])
        #expect(buttons(digits) == ["Cancel"], "the phone has no yes of its own")
        #expect(connecting.last?.frame == digits.last?.frame, "Cancel doesn't move")
        digits.last?.press()
        await entry.settled()
        #expect(entry.pairing == nil && entry.ended == nil)
    }

    /// They're compared with a terminal's, so they're set as it sets them.
    /// The sans has a narrow 1.
    @Test func theDigitsAreMonospaced() {
        let size = { (digits: String) in NSHostingView(rootView: Digits(digits: digits)).fittingSize }
        #expect(size("111111") == size("000000"))
        let measures = Measures(.large)
        let set = Text(verbatim: "000 000").font(measures.mono(.largeTitle))
            .tracking(measures.largeTitle.size * Fixed.digitRoom)
        #expect(size("000000").width == NSHostingView(rootView: set).fittingSize.width)
        #expect(size("000000").height == measures.largeTitle.line + 2 * Space.l)
    }

    /// An update comes before pairing: its button isn't the way forward, and
    /// its symbol, the system's, takes the room the app's own ones do.
    @Test func anUpdateLooksLikeTheOtherStops() async throws {
        let link = StagedLink()
        let stopped = try await entry(paired(link))
        link.lose(.notLetIn)
        try await until { stopped.paired?.session.stop != nil }
        let old = try await entry(
            StagedKeeper(.nothing, .ends(.update(.mac, words: "this app needs a newer Forge"))))
        old.pair(with: Self.code)
        await old.settled()
        let wrong = try await entry(StagedKeeper(.nothing, .ends(.wrongMac)))
        wrong.pair(with: Self.code)
        await wrong.settled()
        for setting in Self.settings {
            let (locked, update) = (try await stage(stopped, setting), try await stage(old, setting))
            #expect(try await locked.heard().first?.frame.minY == update.heard().first?.frame.minY)
            let picture = try update.picture()
            #expect(!picture.hasMark(.accentFill, setting.scheme) && picture.has(.raised, setting.scheme))
            #expect(try await stage(wrong, setting).picture().hasMark(.accentFill, setting.scheme))
            let top = Stage.statusBar + Fixed.aloneTop * setting.screen.height
            let symbol = CGRect(
                x: 0, y: top, width: setting.screen.width, height: Fixed.aloneSymbol)
            let wide = { (drawn: Drawn) in
                stride(from: 0, to: symbol.width, by: 0.5).count {
                    let column = CGRect(x: $0, y: symbol.minY, width: 0.5, height: symbol.height)
                    return !drawn.isOnly(.canvas, in: column, setting.scheme)
                }
            }
            #expect(abs(CGFloat(wide(picture)) / 2 - Fixed.aloneSystemSymbol) <= 1.5)
        }
    }

    @Test func theTwoEndsWithAScreenOfTheirOwn() async throws {
        let ends: [(PairingEnd, String, [String])] = [
            (.wrongMac, "pair-wrong-mac", ["This isn't the Mac that showed the code", "Nothing was sent."]),
            (
                .update(.mac, words: "this app needs a newer Forge"), "pair-update",
                ["Update Forge on your Mac", "this app needs a newer Forge"]
            ),
            (
                .update(.app, words: "this app is too old"), "pair-update-app",
                ["Update Forge on this phone", "this app is too old"]
            ),
        ]
        for (end, name, says) in ends {
            let entry = try await entry(StagedKeeper(.nothing, .ends(end)))
            entry.pair(with: Self.code)
            await entry.settled()
            #expect(try await draw(entry, name).map(\.label) == says + ["Pair again"], "\(name)")
        }
        // From a phone that's paired there's a way back to where it began.
        let link = StagedLink()
        let keeper = paired(link)
        keeper.goes.withLock { $0 = .ends(.wrongMac) }
        let entry = try await entry(keeper)
        link.lose(.notLetIn)
        try await until { entry.paired?.session.stop != nil }
        entry.pair(with: Self.code)
        await entry.settled()
        let heard = try await stage(entry, Self.settings[0]).heard()
        #expect(buttons(heard) == ["Pair again", "Cancel"])
        heard.last?.press()
        #expect(entry.ended == nil && entry.paired?.session.stop?.kind == .notLetIn)
    }

    // MARK: The start

    @Test func nothingShowsUntilTheKeysAreReadAndThenTheMark() async throws {
        #expect(EnvironmentValues().skeletonPause == .milliseconds(400))
        let entry = try await entry(StagedKeeper(.waits))
        for setting in Self.settings {
            let early = setting.with { $0.pause = .seconds(3_600) }
            let whole = CGRect(origin: .zero, size: setting.screen)
            let before = try await stage(entry, early).picture()
            #expect(before.isOnly(.canvas, in: whole, setting.scheme))
            let late = try await stage(entry, setting).picture()
            let middle = whole.insetBy(
                dx: (whole.width - Fixed.diamond) / 2, dy: (whole.height - Fixed.diamond) / 2)
            #expect(late.has(.accentFill, in: middle, setting.scheme))
            try late.keep("start-\(setting.name)")
        }
    }

    /// Neither is Welcome: the phone may be paired.
    @Test func keysThatArentReadSaySoAndNothingElse() async throws {
        let closed = try await draw(try await entry(StagedKeeper(.end(.closed))), "keys-closed")
        #expect(
            closed.map(\.label) == [
                "Forge can't open its keys",
                "iOS didn't let it read them on this phone. Try again, and restart the phone if that doesn't help.",
                "Try again",
            ])
        let keeper = StagedKeeper(.end(.unreadable), .ends(.refused))
        let entry = try await entry(keeper)
        let says = [
            "Forge can't read this phone's pairing",
            "A newer version of the app may have written it. Update the app, or pair again. Nothing was deleted.",
        ]
        let unreadable = try await draw(entry, "pairing-unreadable")
        #expect(unreadable.map(\.label) == says + ["Pair again"])
        // A pairing that failed goes back to where it began.
        entry.pair(with: Self.code)
        await entry.settled()
        let failed = try await stage(entry, Self.settings[0]).heard()
        #expect(failed.map(\.label) == says + ["Pairing was refused on your Mac.", "Pair again"])
    }

    // MARK: Not let in

    @Test(arguments: [
        (Why.notLetIn, "not-let-in", "This phone isn't let in"),
        (.wrongMac, "not-your-mac", "This isn't your Mac"),
    ])
    func aMacThatStopsItCoversTheFactory(why: Why, name: String, title: String) async throws {
        let link = StagedLink()
        let keeper = paired(link)
        let entry = try await entry(keeper)
        let session = try #require(entry.paired?.session)
        try await until { session.shown != nil }
        link.lose(why)
        try await until { session.stop != nil }
        let ways = ["Try again", "Pair again", "Forget this Mac"]
        let heard = try await draw(entry, name)
        #expect(heard.first?.label == title && heard.count == 5)
        #expect(buttons(heard) == ways)
        #expect(!heard.contains { !$0.isOn })

        // A failed "Pair again" is said here, and not on Welcome.
        keeper.goes.withLock { $0 = .ends(.badCode) }
        entry.pair(with: Self.code)
        await entry.settled()
        let failed = try await draw(entry, "\(name)-failed")
        #expect(failed.first?.label == title)
        #expect(failed.suffix(4).map(\.label) == [Self.words[0].1] + ways)

        // And so is a Mac that couldn't be forgotten.
        keeper.refusesToForget.withLock { $0 = true }
        await entry.forget()
        let kept = try await stage(entry, Self.settings[0]).heard()
        #expect(kept.first?.label == title)
        #expect(
            kept.suffix(4).first?.label
                == "This phone couldn't delete its keys. Try again, and restart the phone if that doesn't help."
        )
    }

    /// The button alone forgets nothing.
    @Test func forgettingAsksFirst() async throws {
        let link = StagedLink()
        let keeper = paired(link)
        let entry = try await entry(keeper)
        link.lose(.notLetIn)
        try await until { entry.paired?.session.stop != nil }
        #expect(
            StopScreen.forgets(1)
                == "This phone's keys for it are deleted. If your Mac still lists this phone, run forge phone remove 1 there."
        )
        let stopped = try await stage(entry, Self.settings[0])
        let forget = try #require(
            try await stopped.heard().first { $0.label == "Forget this Mac" })
        forget.press()
        try await stopped.settle()
        #expect(keeper.asked.withLock(\.self) == [], "nothing before you said so")
        #expect(entry.paired?.mac == "studio-mac")
        await entry.forget()
        #expect(keeper.asked.withLock(\.self) == ["forget"])
        let heard = try await stage(entry, Self.settings[0]).heard()
        #expect(buttons(heard) == ["Paste the code"])
    }

    // MARK: Pairing again from the factory

    /// A Mac that removed its last phone looks like one that sleeps. The
    /// other three say nothing of a pairing.
    @Test func onlyAMacThatIsntConnectedOffersToPairAgain() throws {
        let way = PairAgain(mac: "studio-mac") {}
        let reach = { (why: Why) in Reach(why, at: .now, stoodAt: nil) }
        #expect(FactoryMenu.offers(way, reach(.macAway))?.mac == "studio-mac")
        for why in [Why.relayAway, .offline, .tooMany] {
            let said = try #require(reach(why))
            #expect(FactoryMenu.offers(way, said) == nil, "\(why)")
        }
        #expect(FactoryMenu.offers(way, nil) == nil, "not before it's said")
        #expect(FactoryMenu.offers(nil, reach(.macAway)) == nil, "the made-up factory has none")
    }

    /// The factory stays, and so does its pairing: the sheet alone says it.
    @Test func aPairingThatFailsOverTheFactoryLeavesItAsItWas() async throws {
        let link = StagedLink()
        let keeper = paired(link)
        let entry = try await entry(keeper)
        let session = try #require(entry.paired?.session)
        link.lose(.macAway)
        keeper.goes.withLock { $0 = .ends(.badCode) }
        entry.pair(with: Self.code)
        await entry.settled()
        #expect(entry.endedOverFactory == .badCode)
        #expect(entry.paired?.session === session && keeper.asked.withLock(\.self) == ["pair"])
        entry.goBack()
        #expect(entry.endedOverFactory == nil)

        // These have a screen of their own, and so has a stop.
        keeper.goes.withLock { $0 = .ends(.wrongMac) }
        entry.pair(with: Self.code)
        await entry.settled()
        #expect(entry.ended == .wrongMac && entry.endedOverFactory == nil)
        keeper.goes.withLock { $0 = .ends(.badCode) }
        entry.pair(with: Self.code)
        await entry.settled()
        link.lose(.notLetIn)
        try await until { session.stop != nil }
        #expect(entry.ended == .badCode && entry.endedOverFactory == nil)
    }

    @Test func theSheetComesAgainOnlyOnceItsGone() {
        var pasting = Pasting()
        pasting.open()
        #expect(pasting.isShown)
        // The code is taken, and the pairing fails before the sheet is gone.
        pasting.take()
        pasting.failed()
        #expect(!pasting.isShown)
        #expect(!pasting.wentAway(hasFailed: true) && pasting.isShown)
        // It fails after that.
        pasting.take()
        #expect(!pasting.wentAway(hasFailed: false) && !pasting.isShown)
        pasting.failed()
        #expect(pasting.isShown)
        // You close it, and it stays closed.
        pasting.isShown = false
        #expect(pasting.wentAway(hasFailed: true) && !pasting.isShown)
    }

    @Test func theSheetSaysHowThePairingFailed() async throws {
        for (end, name) in [
            (nil, "empty"), (.badCode, "failed"), (.faceIDOff, "face-id-off"),
        ] as [(PairingEnd?, String)] {
            for setting in Self.settings {
                let sheet = PasteSheet(ended: end, read: StagedKeeper().reading) { _ in }
                let stage = try await Stage(sheet.background(Paint.panel), of: none, setting)
                let heard = try await stage.heard()
                try stage.picture().keep("pair-again-\(name)-\(setting.name)")
                let said = Self.words.first { $0.0 == end }?.1
                #expect(heard.contains { $0.label == said } == (end != nil), "\(name)")
                #expect(
                    heard.contains { $0.label == "Open Settings" } == (end == .faceIDOff), "\(name)")
                #expect(heard.first { $0.label == "Pair" }?.isOn == false, "\(name)")
            }
        }
    }

    // MARK: The app comes and goes

    @Observable
    final class Phase {
        var now = ScenePhase.background
    }

    private struct InPhase: View {
        let phase: Phase
        let entry: Entry

        var body: some View { EntryView(entry: entry).environment(\.scenePhase, phase.now) }
    }

    /// The whole app, told by the system where it is.
    @Test func onlyLeavingTheAppEndsAPairing() async throws {
        let entry = Entry(StagedKeeper(), clock: .demo())
        let phase = Phase()
        let stage = try await Stage(
            InPhase(phase: phase, entry: entry), of: none, Self.settings[0])
        let isReading = {
            if case .reading = entry.stage { true } else { false }
        }
        #expect(isReading() && !entry.isReading, "the phone may be locked")
        phase.now = .inactive
        try await stage.settle()
        #expect(isReading() && !entry.isReading)
        phase.now = .active
        try await until { !isReading() }

        entry.pair(with: Self.code)
        try await until { entry.pairing == .digits("482913") }
        phase.now = .inactive
        try await stage.settle()
        #expect(entry.pairing == .digits("482913") && !entry.isLeaving, "under Control Center")
        phase.now = .active
        try await stage.settle()
        #expect(entry.pairing == .digits("482913") && !entry.isLeaving)
        phase.now = .background
        try await until { entry.pairing == nil }
        #expect(entry.ended == .left)
    }

    // MARK: The paste sheet

    private func sheet(
        _ text: String?, _ setting: Setting, pair: @escaping (String) -> Void = { _ in }
    ) async throws -> Stage {
        var draft = CodeDraft()
        if let text { draft.paste(text) }
        let form = Sheet(session: nil, title: Text("Paste the code")) {
            PasteForm(draft, read: StagedKeeper().reading, pair: pair).padding(.top, Space.s)
        }
        return try await Stage(form.background(Paint.panel), of: none, setting)
    }

    /// As many narrow letters fill as many lines as wide ones.
    @Test func theCodeIsMonospaced() {
        let height = { (letter: String, count: Int) in
            var draft = CodeDraft()
            draft.paste(String(repeating: letter, count: count))
            let form = PasteForm(draft, read: StagedKeeper().reading) { _ in }
            return NSHostingView(rootView: form.frame(width: 300)).fittingSize.height
        }
        #expect(height("I", 200) == height("M", 200))
        #expect(height("I", 200) > height("I", 1), "it grew past its least height")
    }

    @Test func onlyACodeCanBePaired() async throws {
        let wrong = "That isn't a Forge pairing code."
        let newer = "This code is from a newer Forge. Update the app."
        for (name, text, problem) in [
            ("pair-paste-empty", nil, nil), ("pair-paste", Self.code, nil),
            ("pair-paste-wrong", "forge phone pair", wrong), ("pair-paste-newer", "FORGE2:ABC", newer),
        ] as [(String, String?, String?)] {
            for setting in Self.settings {
                var paired: [String] = []
                let stage = try await sheet(text, setting) { paired.append($0) }
                let heard = try await stage.heard()
                try stage.picture().keep("\(name)-\(setting.name)")
                let said = heard.filter { [wrong, newer].contains($0.label) }.map(\.label)
                #expect(said == [problem].compactMap(\.self), "\(name)")
                let pair = try #require(heard.first { $0.label == "Pair" }, "\(name)")
                #expect(pair.isOn == (text == Self.code), "\(name)")
                if pair.isOn { pair.press() }
                #expect(paired == (pair.isOn ? [Self.code] : []), "\(name)")
            }
        }
    }
}
