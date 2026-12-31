import ForgeLink
import ForgeStore
import SwiftUI

/// The app on a real Mac: the way in, and then its factory.
public struct EntryView: View {
    let entry: Entry

    @State private var scanning = Scanning()
    /// The paste sheet alone, from Welcome. The scanner has one of its own.
    @State private var isPasting = false
    @Environment(\.scenePhase) private var phase

    public init(entry: Entry) { self.entry = entry }

    public var body: some View {
        EntryScreen(entry: entry) {
            scanning.open()
        } paste: {
            isPasting = true
        }
        .sheet(isPresented: $isPasting) { PasteSheet(read: entry.reading, pair: pairPasted) }
        .covers(isPresented: $scanning.isShown, onDismiss: scannerWentAway) {
            ScanCover(
                ended: entry.endedOverFactory, tried: scanning.tried, read: entry.reading,
                pair: pairScanned)
        }
        .keepsAwake(entry.pairing != nil)
        .onChange(of: entry.endedOverFactory) { _, end in
            if end != nil { scanning.failed() }
        }
        .onChange(of: entry.pairing == nil) { _, isOver in
            if isOver, entry.endedOverFactory == nil { scanning.forget() }
        }
        .environment(\.appLock, entry.lock)
        .modifier(Covered(entry: entry))
        .onChange(of: phase, initial: true) { _, phase in follow(phase) }
    }

    private func pairPasted(_ text: String) {
        isPasting = false
        entry.pair(with: text)
    }

    /// Scanned, or pasted over the scanner: both go.
    private func pairScanned(_ text: String) {
        scanning.take(text)
        entry.pair(with: text)
    }

    private func scannerWentAway() {
        let hasFailed = entry.endedOverFactory != nil
        if scanning.wentAway(hasFailed: hasFailed), hasFailed { entry.goBack() }
    }

    private func follow(_ phase: ScenePhase) {
        switch phase {
        case .active: entry.cameToFront()
        case .background:
            entry.wentToBack()
            finish { await entry.hasLeft() }
        // As under Control Center. The app is still there.
        case .inactive: entry.becameInactive()
        @unknown default: entry.becameInactive()
        }
    }
}

extension Entry {
    /// How the last pairing failed, while the factory shows: it has no place
    /// for that, as the other screens do.
    var endedOverFactory: PairingEnd? {
        guard pairing == nil, let paired, paired.session.stop == nil, ended?.words != nil
        else { return nil }
        return ended
    }
}

/// One of them at a time, each in place of the one before.
struct EntryScreen: View {
    let entry: Entry
    let scan: () -> Void
    let paste: () -> Void

    /// Each with all it shows. Two are equal when they're the same screen:
    /// what changes on one doesn't fade.
    private enum Shown: Equatable {
        case pairing(Entry.Pairing)
        case wrongMac
        case update(Why.Side, String)
        case reading, closed, unreadable, welcome
        case stop(Entry.Paired, Stop)
        case factory(Entry.Paired)

        static func == (one: Shown, other: Shown) -> Bool {
            // On `one` alone, so that a new screen has to be handled here.
            switch one {
            case .pairing: if case .pairing = other { true } else { false }
            case .wrongMac: if case .wrongMac = other { true } else { false }
            case .update(let side, let words):
                if case .update(side, words) = other { true } else { false }
            case .reading: if case .reading = other { true } else { false }
            case .closed: if case .closed = other { true } else { false }
            case .unreadable: if case .unreadable = other { true } else { false }
            case .welcome: if case .welcome = other { true } else { false }
            case .stop: if case .stop = other { true } else { false }
            case .factory: if case .factory = other { true } else { false }
            }
        }
    }

    private var shown: Shown {
        if let pairing = entry.pairing { return .pairing(pairing) }
        switch entry.ended {
        case .wrongMac: return .wrongMac
        case .update(let side, let words): return .update(side, words)
        default: break
        }
        return switch entry.stage {
        case .reading: .reading
        case .closed: .closed
        case .unreadable: .unreadable
        case .unpaired: .welcome
        case .paired(let paired):
            if let stop = paired.session.stop { .stop(paired, stop) } else { .factory(paired) }
        }
    }

    var body: some View {
        ZStack {
            Rectangle().fill(Paint.canvas).ignoresSafeArea()
            screen.transition(.opacity)
        }
        .animation(Motion.fade, value: shown)
        .monospacedDigit()
    }

    @ViewBuilder private var screen: some View {
        switch shown {
        case .pairing(let pairing):
            PairingScreen(pairing: pairing, isLeaving: entry.isLeaving, cancel: entry.cancel)
        case .wrongMac:
            Alone {
                AloneSymbol(.onMac)
                AloneTitle("This isn't the Mac that showed the code")
                AloneWords("Nothing was sent.")
            } foot: {
                pairAgain(.main)
            }
        case .update(let side, let words):
            // It fails until something is updated, so it's not the way forward.
            UpdateScreen(side: side, words: words) { pairAgain(.standard) }
        case .reading: ReadingKeys()
        case .closed:
            Alone {
                AloneSymbol(.locked)
                AloneTitle("Forge can't open its keys")
                AloneWords(
                    "iOS didn't let it read them on this phone. Try again, and restart the phone if that doesn't help."
                )
            } foot: {
                WideButton("Try again", act: entry.readAgain).disabled(entry.isReading)
            }
        case .unreadable:
            Alone {
                AloneSymbol(.failed)
                AloneTitle("Forge can't read this phone's pairing")
                AloneWords(
                    "A newer version of the app may have written it. Update the app, or pair again. Nothing was deleted."
                )
            } foot: {
                EntryFailure(entry.ended)
                WideButton("Pair again", act: scan)
            }
        case .welcome: Welcome(ended: entry.ended, scan: scan, paste: paste)
        case .stop(let paired, let stop):
            StopScreen(entry: entry, paired: paired, stop: stop, scan: scan)
        case .factory(let paired):
            RootView(session: paired.session, pairAgain: PairAgain(mac: paired.mac, act: scan))
        }
    }

    /// After a pairing that ended on a screen of its own. Where there's
    /// something to go back to, there's a way.
    @ViewBuilder private func pairAgain(_ kind: WideButton.Kind) -> some View {
        WideButton("Pair again", kind, act: scan)
        switch entry.stage {
        case .paired, .unreadable: WideButton("Cancel", .plain, act: entry.goBack)
        case .reading, .closed, .unpaired: EmptyView()
        }
    }
}

/// Until the Keychain was read: nothing, and after a while the app's mark.
private struct ReadingKeys: View {
    @State private var isLate = false

    var body: some View {
        AppMark()
            .opacity(isLate ? 1 : 0)
            .animation(Motion.fade, value: isLate)
            .accessibilityHidden(!isLate)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .ignoresSafeArea()
            .late($isLate, while: true)
    }
}
