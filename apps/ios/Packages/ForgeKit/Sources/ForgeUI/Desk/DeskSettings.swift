#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// Factory defaults, usage limits, connections and paired devices.
struct DeskSettings: View {
    let session: Session
    let store: FactoryStore

    /// Why the last change didn't work.
    @State private var problem: String?
    @Environment(\.pairedForge) private var entry

    var body: some View {
        let shelf = store.shelf
        let isRead = !store.isHere || (shelf.settings.value != nil && shelf.atOnce.value != nil)
        Page(
            session, store, .chats,
            needs: store.isHere
                ? [.bots, .settings, .atOnce, .secrets, .servers, .phones] : [.bots],
            problems: store.isHere
                ? [shelf.settings.problem, shelf.atOnce.problem] : [],
            isRead: isRead, hasPrompt: false
        ) { _ in
            if let problem { FailureLine(words: flowing(problem)) }
        } content: { _ in
            bots
            if store.isHere {
                DeskAccess(session: session, store: store)
                DeskPhones(session: session, store: store)
            }
            if let entry, let paired = entry.paired { away(entry, paired) }
        }
        .onDesk("Settings")
    }

    @ViewBuilder
    private var bots: some View {
        let shelf = store.shelf
        SectionLabel(name: "Bots", isFirst: true)
        SettingsRows {
            if let atOnce = shelf.atOnce.value {
                SettingsRow(
                    symbol: .people, name: "Working at once",
                    why: "More get more done, and use your Mac and your plan faster."
                ) {
                    Stepper(
                        value: Binding(
                            get: { atOnce.runs },
                            set: { number in change { await store.set(botsAtOnce: number) } }),
                        in: 1...max(1, atOnce.most)
                    ) {
                        Text(atOnce.runs, format: .number).type(.body).foregroundStyle(Paint.text)
                    }
                }
            }
            if let settings = shelf.settings.value {
                SettingsRow(
                    symbol: .again, name: "Go on after a usage limit",
                    why: "Work that stopped starts again by itself once the limit resets."
                ) {
                    SettingsSwitch("Go on after a usage limit", isOn: settings.goOnAfterLimit) { isOn in
                        change { await store.set(goesOnAfterLimit: isOn) }
                    }
                }
            }
            SettingsRow(
                symbol: .model, name: "Model", why: "What the bots think with. One that has its own keeps it."
            ) {
                DeskModel(store: store)
            }
        }
    }

    /// The Mac that runs this Forge, where it's another one.
    @ViewBuilder
    private func away(_ entry: Entry, _ paired: Entry.Paired) -> some View {
        SectionLabel(name: "The Mac that runs Pixelbots")
        if entry.couldntForget { FailureLine(words: DeskForget.failed) }
        SettingsRow(
            symbol: .mac, name: "\(inALine(paired.mac))",
            why: "What isn't here is set up on that Mac."
        ) {
            DeskForget(entry: entry, paired: paired)
        }
    }

    private func change(_ set: @escaping () async -> String?) {
        Task { problem = await set() }
    }
}

/// Settings under each other, with a line between two from where their words
/// begin.
struct SettingsRows<Rows: View>: View {
    @ViewBuilder let rows: Rows

    var body: some View { Ruled(from: Desk.tile + Space.m) { rows } }
}

/// What's set, one line on what it does, and its control at the right.
struct SettingsRow<Control: View>: View {
    let symbol: Symbol
    /// A bot's face in the symbol's place, for what it does.
    var look: Look?
    let name: LocalizedStringKey
    let why: LocalizedStringKey
    var failure: LocalizedStringKey?
    /// The page that says more of it.
    var opens: Place?
    @ViewBuilder let control: Control

    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        HStack(spacing: Space.l) {
            if let opens {
                Button { whereabouts.push(opens) } label: { words }
                    .buttonStyle(.plain)
                    .hovered()
            } else {
                words
            }
            control
        }
        .padding(.vertical, Space.m)
        .accessibilityElement(children: .contain)
    }

    private var words: some View {
        HStack(spacing: Space.m) {
            DeskTile {
                if let look { FaceView(look: look, pixel: Pixel.name) } else {
                    symbol.drawn(Desk.icon)
                }
            }
            VStack(alignment: .leading, spacing: Space.xs) {
                Text(name).type(.body).foregroundStyle(Paint.text)
                Text(why).type(.footnote).foregroundStyle(Paint.muted)
                if let failure {
                    HStack(alignment: .firstTextBaseline, spacing: Space.xs) {
                        Symbol.failed.drawn(Desk.icon).foregroundStyle(Paint.failed).accessibilityHidden(true)
                        Text(failure).type(.footnote).foregroundStyle(Paint.text)
                    }
                }
            }
            Spacer(minLength: Space.m)
        }
        .contentShape(.rect)
    }
}
#endif
