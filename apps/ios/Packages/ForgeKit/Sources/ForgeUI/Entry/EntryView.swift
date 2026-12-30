import ForgeLink
import ForgeStore
import SwiftUI

/// The app on a real Mac: the way in, and then its factory.
public struct EntryView: View {
    let entry: Entry

    @State private var isPasting = false
    @Environment(\.scenePhase) private var phase

    public init(entry: Entry) { self.entry = entry }

    public var body: some View {
        EntryScreen(entry: entry) { isPasting = true }
            .sheet(isPresented: $isPasting) { PasteSheet(entry: entry) }
            .keepsAwake(entry.pairing != nil)
            .onChange(of: phase, initial: true) { _, phase in follow(phase) }
    }

    private func follow(_ phase: ScenePhase) {
        switch phase {
        case .active: entry.cameToFront()
        case .background: entry.wentToBack()
        // As under Control Center. The app is still there.
        case .inactive: break
        @unknown default: break
        }
    }
}

/// One of them at a time, each in place of the one before.
struct EntryScreen: View {
    let entry: Entry
    let paste: () -> Void

    private enum Shown: Hashable {
        case pairing, wrongMac, reading, closed, unreadable, welcome, factory
        case update(Why.Side, String)
        case stop
    }

    private var shown: Shown {
        if entry.pairing != nil { return .pairing }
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
        case .paired(let paired): paired.session.stop == nil ? .factory : .stop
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
        case .pairing:
            // It fades out as it was.
            PairingScreen(
                pairing: entry.pairing ?? .connecting, isLeaving: entry.isLeaving,
                cancel: entry.cancel)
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
                WideButton("Pair again", act: paste)
            }
        case .welcome: Welcome(ended: entry.ended, paste: paste)
        case .stop:
            if let paired = entry.paired, let stop = paired.session.stop {
                StopScreen(entry: entry, paired: paired, stop: stop, paste: paste)
            }
        case .factory:
            if let session = entry.paired?.session { RootView(session: session) }
        }
    }

    /// After a pairing that ended on a screen of its own. Where there's
    /// something to go back to, there's a way.
    @ViewBuilder private func pairAgain(_ kind: WideButton.Kind) -> some View {
        WideButton("Pair again", kind, act: paste)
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
