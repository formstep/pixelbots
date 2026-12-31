#if os(macOS)
import ForgeLink
import ForgeStore
import ForgeText
import SwiftUI

/// Where the Forge is that the Mac app shows.
public enum DeskForge: String, Sendable {
    /// forged runs beside the app.
    case here
    /// It runs on another Mac, which this one is paired with as a phone is.
    case away
}

/// What the app can open, made when it's asked for: nothing is connected to
/// before you chose it.
public struct DeskForges {
    /// The forged on this Mac.
    let here: () -> Session
    /// The made-up factory, and its results.
    let demo: () -> (Session, [Proof])
    /// The pairing with another Mac.
    let away: Entry

    public init(
        here: @escaping () -> Session, demo: @escaping () -> (Session, [Proof]), away: Entry
    ) {
        (self.here, self.demo, self.away) = (here, demo, away)
    }
}

/// The Mac app's window: which Forge, asked once, and then its factory.
public struct DeskStart: View {
    private enum Open {
        case here(Session)
        case demo(Session, [Proof])
        case away
    }

    let forges: DeskForges
    /// `-open`, for a script.
    let opening: String?

    /// What you chose, until you choose again. The made-up factory isn't kept.
    @AppStorage private var kept: DeskForge?
    @State private var open: Open?

    public init(_ forges: DeskForges, keptIn defaults: UserDefaults = .standard, opening: String? = nil) {
        (self.forges, self.opening) = (forges, opening)
        _kept = AppStorage("forge", store: defaults)
    }

    public var body: some View {
        Group {
            switch open {
            case .here(let session): DeskView(session: session, opening: opening)
            case .demo(let session, let results):
                DeskView(session: session, results: results, opening: opening)
            case .away: DeskAway(entry: forges.away, opening: opening)
            case nil: DeskWhere(choose: choose) { open = .demo($0, $1) } demo: { forges.demo() }
            }
        }
        .environment(\.chooseForge, chooseAgain)
        .onAppear {
            if open == nil, let kept { choose(kept) }
        }
    }

    private func choose(_ forge: DeskForge) {
        kept = forge
        switch forge {
        case .here: open = .here(forges.here())
        case .away: open = .away
        }
    }

    /// Back to the question. A pairing stays: `Forget` ends it.
    private func chooseAgain() {
        switch open {
        case .here(let session), .demo(let session, _): session.end()
        case .away: forges.away.wentToBack()
        case nil: break
        }
        (open, kept) = (nil, nil)
    }
}

extension EnvironmentValues {
    /// Leaves this Forge for another. None where the app was started with one.
    @Entry var chooseForge: (() -> Void)?
    /// Starts the forged on this Mac. Gives what to say if it didn't start.
    /// None where the app has no forged to start.
    @Entry public var startForge: (@Sendable () async -> String?)?
    /// The pairing with the Mac that's shown, where it's another one.
    @Entry var pairedForge: Entry?
}

/// The first question. Each answer says what comes of it.
private struct DeskWhere: View {
    let choose: (DeskForge) -> Void
    let look: (Session, [Proof]) -> Void
    let demo: () -> (Session, [Proof])

    var body: some View {
        DeskAlone {
            AppMark()
            Text("Where is your Forge?")
                .type(.title1)
                .foregroundStyle(Paint.text)
                .accessibilityAddTraits(.isHeader)
                .padding(.bottom, Space.l)
        } foot: {
            VStack(spacing: Space.s) {
                DeskWay(
                    symbol: "desktopcomputer", name: "On this Mac",
                    why: "Your bots work here, beside this window."
                ) { choose(.here) }
                DeskWay(
                    symbol: "macbook.and.iphone", name: "On another Mac",
                    why: "Follow them from here. You pair the two Macs once."
                ) { choose(.away) }
                DeskWay(
                    symbol: "eyes", name: "Just look around",
                    why: "A made-up factory. Nothing in it is real."
                ) {
                    let (session, results) = demo()
                    look(session, results)
                }
            }
        }
    }
}

/// One of the ways to go, as wide as the others.
private struct DeskWay: View {
    let symbol: String
    let name: LocalizedStringKey
    let why: LocalizedStringKey
    let act: () -> Void

    var body: some View {
        Button(action: act) {
            HStack(spacing: Space.m) {
                Image(systemName: symbol)
                    .foregroundStyle(Paint.muted)
                    .frame(width: Desk.button)
                    .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 0) {
                    Text(name).type(.headline).foregroundStyle(Paint.text)
                    Text(why).type(.subheadline).foregroundStyle(Paint.muted)
                }
                .multilineTextAlignment(.leading)
                Spacer(minLength: 0)
            }
            .padding(.vertical, Space.m)
            .padding(.horizontal, Space.l)
            .background(Paint.panel, in: .rect(cornerRadius: Corner.box))
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .hovered(Corner.box, wider: 0)
        .accessibilityElement(children: .combine)
    }
}

/// The window with one thing in it, in its middle.
struct DeskAlone<Content: View, Foot: View>: View {
    @ViewBuilder let content: Content
    @ViewBuilder let foot: Foot

    var body: some View {
        VStack(spacing: Space.xl) {
            VStack(spacing: Space.m) { content }
                .multilineTextAlignment(.center)
            foot
        }
        .frame(maxWidth: Desk.alone)
        .padding(Space.xxxl)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Paint.canvas)
        .contentShape(.rect)
        .gesture(WindowDragGesture())
        .frame(minWidth: Desk.leastWindow.width, minHeight: Desk.leastWindow.height)
        .ignoresSafeArea()
        .tint(Paint.accentFill)
        .monospacedDigit()
        .environment(\.isDesk, true)
    }
}
#endif
