#if os(macOS)
import AppKit
import ForgeLink
import ForgeStore
import ForgeText
import SwiftUI

/// A Forge on another Mac: this one is paired with it as a phone is, and then
/// its factory shows (docs/spec-ios.md §5.1, §5.16).
struct DeskAway: View {
    let entry: Entry
    var opening: String?

    /// Whether you pair again over a pairing that's there.
    @State private var isPairingAgain = false

    var body: some View {
        screen
            .animation(Motion.fade, value: entry.pairing)
            .environment(\.device, .away)
            .environment(\.pairedForge, entry)
            .keepsAwake(entry.pairing != nil)
            .onAppear { entry.cameToFront() }
            .onReceive(Self.word(NSWorkspace.willSleepNotification)) { _ in entry.wentToBack() }
            .onReceive(Self.word(NSWorkspace.didWakeNotification)) { _ in entry.cameToFront() }
            .onChange(of: entry.pairing == nil) { _, isOver in
                if isOver, entry.ended == nil { isPairingAgain = false }
            }
    }

    private static func word(_ name: Notification.Name) -> NotificationCenter.Publisher {
        NSWorkspace.shared.notificationCenter.publisher(for: name)
    }

    @ViewBuilder private var screen: some View {
        if let pairing = entry.pairing {
            DeskPairing(pairing: pairing, isLeaving: entry.isLeaving, cancel: entry.cancel)
        } else if isPairingAgain {
            DeskCode(entry: entry) {
                isPairingAgain = false
                entry.goBack()
            }
        } else {
            switch entry.stage {
            case .reading: Rectangle().fill(Paint.canvas).ignoresSafeArea()
            case .unpaired: DeskCode(entry: entry, back: nil)
            case .closed:
                DeskStopped(
                    symbol: .locked, title: "Forge can't open its keys",
                    words: "This Mac didn't let it read them. Try again, and restart the Mac if that doesn't help."
                ) {
                    Button("Try again", action: entry.readAgain)
                        .buttonStyle(AnswerStyle(isFirst: true))
                        .disabled(entry.isReading)
                }
            case .unreadable:
                DeskStopped(
                    symbol: .failed, title: "Forge can't read this Mac's pairing",
                    words: "A newer version of the app may have written it. Update the app, or pair again. Nothing was deleted."
                ) {
                    Button("Pair again") { isPairingAgain = true }
                        .buttonStyle(AnswerStyle(isFirst: true))
                }
            case .paired(let paired):
                if let stop = paired.session.stop {
                    DeskStop(entry: entry, paired: paired, stop: stop) { isPairingAgain = true }
                } else {
                    DeskView(session: paired.session, opening: opening)
                        .id(ObjectIdentifier(paired.session))
                }
            }
        }
    }
}

/// Takes the code the other Mac shows. It's a secret: it goes with this
/// screen, and VoiceOver never reads it.
private struct DeskCode: View {
    let entry: Entry
    /// None where there's nothing to go back to but the first question.
    let back: (() -> Void)?

    @State private var draft = CodeDraft()
    @Environment(\.chooseForge) private var chooseForge

    var body: some View {
        let reading = entry.reading(of: draft.text)
        DeskAlone {
            AppMark()
            Text("Pair with your other Mac")
                .type(.title1)
                .foregroundStyle(Paint.text)
                .accessibilityAddTraits(.isHeader)
            AloneWords("On the Mac that runs Forge, open Settings and press Pair, or run `forge phone pair`. Paste the code from there.")
        } foot: {
            VStack(spacing: Space.m) {
                if let words = failure { FailureLine(words: flowing(words), isCoded: true) }
                DeskField(
                    text: Binding { draft.text } set: { _ = draft.write($0) }, hint: "FORGE1:…",
                    isCode: true, isSecret: true)
                    .lineLimit(1...Fixed.codeLines)
                if let problem = draft.problem(reading) { FailureLine(words: problem) }
                HStack(spacing: Space.s) {
                    if let back = back ?? chooseForge {
                        Button("Back", action: back).buttonStyle(AnswerStyle())
                    }
                    Button("Pair") {
                        draft.putAway()
                        entry.pair(with: draft.text)
                    }
                    .buttonStyle(AnswerStyle(isFirst: true))
                    .keyboardShortcut(.defaultAction)
                    .disabled(reading != .code)
                }
                Text("Encrypted between the two Macs. The relay that carries it can't read it.")
                    .type(.footnote)
                    .foregroundStyle(Paint.muted)
                    .multilineTextAlignment(.center)
            }
        }
        // A pasted text is whole at once: what's wrong with it is said.
        .onChange(of: draft.text) { before, text in
            if text.count > before.count + 1 { draft.putAway() }
        }
    }

    private var failure: String? {
        switch entry.ended {
        case .wrongMac: "That isn't the Mac that showed the code. Nothing was sent."
        case .update(let side, let words):
            (side == .app ? "Update this app. " : "Update Forge on the other Mac. ") + words
        case let end: end?.words(on: .away)
        }
    }
}

/// Connecting, then the six digits. The yes is given on the other Mac.
private struct DeskPairing: View {
    let pairing: Entry.Pairing
    let isLeaving: Bool
    let cancel: () -> Void

    var body: some View {
        DeskAlone {
            switch pairing {
            case .connecting:
                AloneTitle("Connecting to the other Mac")
                ProgressView().controlSize(.small).accessibilityHidden(true)
            case .digits(let digits):
                AloneTitle("Is this the number on the other Mac?")
                Digits(digits: digits)
                AloneWords(
                    "Its terminal shows a number too. If they're the same, press `y` there. If not, press `n` and pair again."
                )
            }
        } foot: {
            Button("Cancel", action: cancel)
                .buttonStyle(AnswerStyle())
                .keyboardShortcut(.cancelAction)
                .disabled(isLeaving)
        }
    }
}

/// The other Mac doesn't let this one in, isn't the one it was, or doesn't
/// fit with this app.
private struct DeskStop: View {
    let entry: Entry
    let paired: Entry.Paired
    let stop: Stop
    let pairAgain: () -> Void

    @State private var asks = false
    @Environment(\.chooseForge) private var chooseForge

    var body: some View {
        switch stop.kind {
        case .notLetIn:
            DeskStopped(
                symbol: .locked, title: "This Mac isn't let in",
                words: "It was probably removed on \(inALine(paired.mac)). If you didn't remove it, try again first."
            ) { buttons }
        case .wrongMac:
            DeskStopped(
                symbol: .onMac, title: "This isn't the Mac you paired with",
                words: "Nothing was sent to it. If you removed every phone there and paired one again, pair this Mac again."
            ) { buttons }
        case .update(let side, let words):
            DeskStopped(
                symbol: .warns,
                title: side == .app ? "Update this app" : "Update Forge on the other Mac",
                words: flowing(words)
            ) { buttons }
        }
    }

    private var buttons: some View {
        VStack(spacing: Space.m) {
            if let problem { FailureLine(words: problem) }
            HStack(spacing: Space.s) {
                Button("Try again", action: entry.tryAgain)
                    .buttonStyle(AnswerStyle(isFirst: true))
                    .disabled(stop.isTrying)
                Button("Pair again", action: pairAgain).buttonStyle(AnswerStyle())
                DeskForget(entry: entry, paired: paired)
            }
            if let chooseForge {
                Button("Choose another Forge", action: chooseForge)
                    .buttonStyle(AnswerStyle(isQuiet: true))
            }
        }
    }

    private var problem: String? {
        if entry.couldntForget { return DeskForget.failed }
        guard let reach = stop.reach else { return nil }
        return [
            reach.head(on: .away) + ".", reach.words(in: entry.clock.calendar, on: .away),
        ].filter { !$0.isEmpty }.joined(separator: " ")
    }
}

/// Ends the pairing with the other Mac, once you said yes.
struct DeskForget: View {
    let entry: Entry
    let paired: Entry.Paired

    @State private var asks = false

    static let failed =
        "This Mac couldn't delete its keys. Try again, and restart the Mac if that doesn't help."

    static func forgets(_ number: Int) -> String {
        "This Mac's keys for it are deleted. If the other Mac still lists this one, run forge phone remove \(number) there."
    }

    var body: some View {
        Button("Forget…") { asks = true }
            .buttonStyle(AnswerStyle())
            .confirmationDialog(
                Text(verbatim: "Forget \(inALine(paired.mac))?"), isPresented: $asks,
                titleVisibility: .visible
            ) {
                Button("Forget", role: .destructive) { Task { await entry.forget() } }
                Button("Cancel", role: .cancel) {}
            } message: {
                Text(verbatim: Self.forgets(paired.number))
            }
    }
}

private struct DeskStopped<Foot: View>: View {
    let symbol: Symbol
    let title: LocalizedStringKey
    let words: String
    @ViewBuilder let foot: Foot

    var body: some View {
        DeskAlone {
            AloneSymbol(symbol)
            AloneTitle(title)
            AloneWords(words)
        } foot: {
            foot
        }
    }
}
#endif
