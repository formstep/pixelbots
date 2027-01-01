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
        let shelf = store.shelf
        let isRead = store.isHere
            ? shelf.settings.value != nil && shelf.atOnce.value != nil : store.routines.isSettled
        Page(
            session, store, .chats,
            needs: store.isHere
                ? [.bots, .settings, .atOnce, .routines, .secrets, .servers, .phones] : [.bots, .routines],
            problems: store.isHere
                ? [shelf.settings.problem, shelf.atOnce.problem, store.routines.problem] : [store.routines.problem],
            isRead: isRead, hasPrompt: false
        ) { _ in
            if let problem { FailureLine(words: flowing(problem)) }
        } content: { _ in
            bots
            routines
            if store.isHere {
                DeskAccess(session: session, store: store)
                DeskPhones(session: session, store: store)
            }
            if let entry, let paired = entry.paired { away(entry, paired) }
            if store.isHere {
                SectionLabel(name: "Knowledge")
                DeskSettingsLink(name: "Knowledge", symbol: .book, place: .knowledge)
                // Keep each repeated bot ID inside its own lazy-row scope.
                // Flattened sibling ForEachs otherwise reuse permission rows
                // for memories as Settings scrolls.
                VStack(alignment: .leading, spacing: 0) {
                    SectionLabel(name: "What bots may do")
                    ForEach(store.team, id: \.id) { bot in
                        DeskSettingsLink(name: "\(inALine(bot.id))", symbol: .people, place: .about(bot.id))
                    }
                }
                VStack(alignment: .leading, spacing: 0) {
                    SectionLabel(name: "Memory")
                    ForEach(store.team, id: \.id) { bot in
                        DeskSettingsLink(name: "\(inALine(bot.id))", symbol: .book, place: .memory(bot.id))
                    }
                }
            }
            SectionLabel(name: "Usage")
            DeskSettingsLink(name: "Used today", symbol: .used, place: .used)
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

    @ViewBuilder
    private var routines: some View {
        if let list = store.routines.value, !list.routines.isEmpty {
            let isPaused = list.pausedAtMs != nil
            SectionLabel(name: "Without being asked")
            SettingsRows {
                if store.isHere {
                    SettingsRow(symbol: .starts, name: "Let bots start by themselves", why: Self.why(list)) {
                        SettingsSwitch("Let bots start by themselves", isOn: !isPaused) { isOn in
                            change { await store.set(routinesPaused: !isOn) }
                        }
                    }
                }
                ForEach(list.routines, id: \.name) { routine in
                    SettingsRow(
                        symbol: .tooMany, look: look(routine), name: "\(readable(routine.name))",
                        why: "\(says(routine))"
                    ) {
                        let isOn = routine.switch == .known(.on)
                        if store.isHere {
                            SettingsSwitch("\(readable(routine.name))", isOn: isOn) { isOn in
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

    /// The face of the bot that a routine starts.
    private func look(_ routine: RoutineInfo) -> Look? {
        guard case .bot(let bot) = routine.action else { return nil }
        return store.looks[bot]
    }

    private static func why(_ list: RoutineList) -> LocalizedStringKey {
        if !list.here { return "Another Mac runs these." }
        return list.pausedAtMs == nil ? "Turn it off to pause everything below." : "Everything below is paused."
    }

    /// `qa · every day at 02:00`
    private func says(_ routine: RoutineInfo) -> String {
        let who =
            switch routine.action {
            case .bot(let bot): bot
            case .workflow(let name), .other(let name): name
            }
        var words = [inALine(who), routine.when.map(inALine)].compactMap(\.self).joined(separator: " · ")
        if routine.switch == .known(.tripped) {
            words += " · stopped by itself after failing too often"
        }
        return words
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
            }
            Spacer(minLength: Space.m)
        }
        .contentShape(.rect)
    }
}
#endif
