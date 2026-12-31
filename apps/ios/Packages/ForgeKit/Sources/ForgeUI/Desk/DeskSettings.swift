#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// What you set yourself: how much the bots do at once, what happens at a
/// usage limit, their model, and what they do without being asked. The rest
/// is the bots' to set up.
struct DeskSettings: View {
    let session: Session
    let store: FactoryStore

    /// Why the last change didn't work.
    @State private var problem: String?
    @Environment(\.pairedForge) private var entry

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: Space.xxl) {
                if let problem { FailureLine(words: flowing(problem)) }
                bots
                routines
                if store.isHere {
                    DeskAccess(session: session, store: store)
                    DeskPhones(session: session, store: store)
                }
                if let entry, let paired = entry.paired { away(entry, paired) }
            }
            .padding(.horizontal, Space.xl)
            .padding(.bottom, Space.xxxl)
            .frame(maxWidth: Desk.settings, alignment: .leading)
            .frame(maxWidth: .infinity)
        }
        .scrollIndicators(.never)
        .underDeskHead("Settings") {}
        .modifier(KeptUp(store: store, needs: store.isHere ? [.bots, .settings, .atOnce, .routines, .secrets, .servers, .phones] : [.bots, .routines]))
    }

    @ViewBuilder
    private var bots: some View {
        VStack(alignment: .leading, spacing: 0) {
            SettingsHead(name: "Bots")
            if store.isHere { limits }
            SettingsRow(symbol: "brain", name: "Model", why: "What the bots think with. One that has its own keeps it.") {
                DeskModel(store: store)
            }
        }
    }

    @ViewBuilder
    private var limits: some View {
        let shelf = store.shelf
            SettingsRow(
                symbol: "person.2", name: "Working at once", why: "More get more done, and use your Mac and your plan faster."
            ) {
                if let atOnce = shelf.atOnce.value {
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
            SettingsRow(
                symbol: "arrow.clockwise", name: "Go on after a usage limit",
                why: "Work that stopped starts again by itself once the limit resets."
            ) {
                if let settings = shelf.settings.value {
                    SettingsSwitch(isOn: settings.goOnAfterLimit) { isOn in
                        change { await store.set(goesOnAfterLimit: isOn) }
                    }
                }
            }
    }

    /// The Mac that runs this Forge, where it's another one.
    private func away(_ entry: Entry, _ paired: Entry.Paired) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            SettingsHead(name: "The Mac that runs Forge")
            if entry.couldntForget { FailureLine(words: DeskForget.failed) }
            SettingsRow(
                symbol: "desktopcomputer", name: "\(inALine(paired.mac))",
                why: "What isn't here is set up on that Mac."
            ) {
                DeskForget(entry: entry, paired: paired)
            }
        }
    }

    @ViewBuilder
    private var routines: some View {
        if let list = store.routines.value, !list.routines.isEmpty {
            let isPaused = list.pausedAtMs != nil
            VStack(alignment: .leading, spacing: 0) {
                SettingsHead(name: "Without being asked")
                if store.isHere {
                    SettingsRow(symbol: "bolt", name: "Let bots start by themselves", why: Self.why(list)) {
                        SettingsSwitch(isOn: !isPaused) { isOn in
                            change { await store.set(routinesPaused: !isOn) }
                        }
                    }
                }
                ForEach(list.routines, id: \.name) { routine in
                    SettingsRow(
                        symbol: "clock", name: "\(readable(routine.name))", why: "\(says(routine))",
                        opens: .routine(routine.name)
                    ) {
                        let isOn = routine.switch == .known(.on)
                        if store.isHere {
                            SettingsSwitch(isOn: isOn) { isOn in
                                change { await store.set(routine.name, isOn: isOn) }
                            }
                        } else {
                            Text(isOn ? "On" : "Off").type(.body).foregroundStyle(Paint.muted)
                        }
                    }
                    .opacity(isPaused ? Desk.off : 1)
                    .disabled(isPaused)
                }
            }
        }
    }

    private static func why(_ list: RoutineList) -> LocalizedStringKey {
        if !list.here { return "Another Mac runs these." }
        return list.pausedAtMs == nil ? "Turn it off to pause everything below." : "Everything below is paused."
    }

    /// `qa, every day at 02:00 · next tomorrow 02:00`
    private func says(_ routine: RoutineInfo) -> String {
        let who =
            switch routine.action {
            case .bot(let bot): bot
            case .workflow(let name), .other(let name): name
            }
        var words = [inALine(who), routine.when.map(inALine)].compactMap(\.self).joined(separator: ", ")
        if routine.switch == .known(.tripped) {
            words += " · stopped by itself after failing too often"
        }
        return words
    }

    private func change(_ set: @escaping () async -> String?) {
        Task { problem = await set() }
    }
}

struct SettingsHead: View {
    let name: LocalizedStringKey

    var body: some View {
        Text(name)
            .type(.headline)
            .foregroundStyle(Paint.text)
            .padding(.bottom, Space.s)
            .accessibilityAddTraits(.isHeader)
    }
}

/// What's set, one line on what it does, and its control at the right.
struct SettingsRow<Control: View>: View {
    let symbol: String
    let name: LocalizedStringKey
    let why: LocalizedStringKey
    /// The page that says more of it.
    var opens: Place?
    @ViewBuilder let control: Control

    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        HStack(spacing: Space.m) {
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
        .overlay(alignment: .bottom) {
            Rectangle().fill(Paint.raised).frame(height: Space.hair)
                .padding(.leading, Desk.tile + Space.m)
        }
        .accessibilityElement(children: .contain)
    }

    private var words: some View {
        HStack(spacing: Space.m) {
            DeskTile { Image(systemName: symbol).imageScale(.small) }
            VStack(alignment: .leading, spacing: Space.xs) {
                Text(name).type(.body).foregroundStyle(Paint.text)
                Text(why).type(.footnote).foregroundStyle(Paint.muted)
            }
            Spacer(minLength: Space.m)
        }
        .contentShape(.rect)
    }
}

/// It shows what holds on the Mac, and moves at once when you click it.
struct SettingsSwitch: View {
    let isOn: Bool
    let set: (Bool) -> Void

    @State private var shown = false

    var body: some View {
        Toggle("", isOn: Binding(get: { shown }, set: { shown = $0; set($0) }))
            .toggleStyle(.switch)
            // The knob is white, as the accent is.
            .tint(Paint.good)
            .labelsHidden()
            .onChange(of: isOn, initial: true) { shown = isOn }
    }
}
#endif
