import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// The factory's schedule and event triggers. Only the Mac hosting the
/// routines can change them. Pausing routines leaves other work alone.
struct RoutinesScreen: View {
    let session: Session
    let store: FactoryStore
    let tab: Tabs

    @Environment(\.isDesk) private var isDesk
    @Environment(\.measures) private var measures

    var body: some View {
        let read = store.routines
        Page(
            session, store, tab, needs: [.bots, .routines], problems: [read.problem],
            isRead: read.value != nil, hasLead: true, hasPrompt: false
        ) { _ in
            if let problem = store.routineChangeProblem { FailureLine(words: flowing(problem)) }
        } content: { _ in
            if let list = read.value {
                if list.routines.isEmpty {
                    EmptyLine("This factory has no routines. Ask the lead in Chat to set one up.")
                } else {
                    schedule(list)
                }
            }
        }
        .environment(\.pageInset, isDesk ? Space.margin : Phone.pageInset)
    }

    @ViewBuilder private func schedule(_ list: RoutineList) -> some View {
        let paused = list.pausedAtMs != nil
        #if os(macOS)
        if isDesk && store.isHere && list.here {
            SettingsRow(
                symbol: .starts, name: "Allow routines to run",
                why: paused ? "Routines are paused. Each keeps its own switch." : "Turn off to pause all routines."
            ) {
                control("Allow routines to run", isOn: !paused) { on in
                    Task { _ = await store.set(routinesPaused: !on) }
                }
            }
            SectionLabel(name: "Routines")
            SettingsRows {
                ForEach(list.routines, id: \.name) { routine in
                    SettingsRow(
                        symbol: .starts, look: look(routine), name: "\(readable(routine.name))",
                        why: "\(details(routine, withFailure: true))"
                    ) {
                        if case .other(let word) = routine.switch {
                            Text(verbatim: inALine(word)).type(.body).foregroundStyle(Paint.muted)
                        } else {
                            control("\(readable(routine.name))", isOn: routine.switch == .known(.on)) { on in
                                Task { _ = await store.set(routine.name, isOn: on) }
                            }
                            .disabled(paused)
                        }
                    }
                }
            }
        } else {
            readOnly(list, paused: paused)
        }
        #else
        readOnly(list, paused: paused)
        #endif
    }

    #if os(macOS)
    // Read back what the Mac saved. A failed write must leave the old position.
    private func control(_ label: LocalizedStringKey, isOn: Bool, set: @escaping @MainActor @Sendable (Bool) -> Void) -> some View {
        Toggle(isOn: Binding(get: { isOn }, set: set)) { EmptyView() }
            .toggleStyle(DeskSwitchStyle())
            .accessibilityLabel(Text(label))
    }
    #endif

    @ViewBuilder private func readOnly(_ list: RoutineList, paused: Bool) -> some View {
        if !isDesk {
            HStack(spacing: Space.m) {
                VStack(alignment: .leading, spacing: Space.xs) {
                    Text("Allow routines to run").type(.headline).foregroundStyle(Paint.text)
                    Text(list.here ? "Manage on your Mac" : "Your paired Mac doesn’t run these routines")
                        .type(.subheadline).foregroundStyle(Paint.muted)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                indicator("Allow routines to run", isOn: !paused)
            }
            .padding(Space.l)
            .background(Paint.panel, in: .rect(cornerRadius: Corner.field))
            .padding(.vertical, Space.m)
        }
        if paused { SectionLabel(name: "Routines are paused", isFirst: true) }
        ForEach(list.routines, id: \.name) { routine in
            Row {
                if let look = look(routine) {
                    FaceView(look: look, pixel: Pixel.row)
                } else {
                    LeadSymbol(symbol: .starts)
                }
            } main: {
                Text(verbatim: readable(routine.name)).type(.body).foregroundStyle(Paint.text)
                Text(verbatim: details(routine)).type(.subheadline).foregroundStyle(Paint.muted)
                if routine.switch == .known(.tripped) {
                    HStack(alignment: .firstTextBaseline, spacing: Space.xs) {
                        if !isDesk {
                            Symbol.failed.drawn(marking: .footnote, measures)
                                .foregroundStyle(Paint.failed)
                                .accessibilityHidden(true)
                        }
                        Text("Stopped after repeated failures").foregroundStyle(isDesk ? Paint.failed : .muted)
                    }
                    .type(.footnote)
                }
            } tail: {
                if !isDesk, case .known(let state) = routine.switch {
                    indicator(readable(routine.name), isOn: state == .on)
                } else {
                    Text(verbatim: status(routine, paused: paused)).type(.subheadline)
                        .foregroundStyle(Paint.muted)
                }
            }
        }
        if isDesk {
            Text(list.here ? "Manage routines on the Mac running this factory." : "This Mac doesn’t run these routines.")
                .type(.footnote).foregroundStyle(Paint.muted).padding(.top, Space.l)
        }
    }

    private func indicator(_ label: String, isOn: Bool) -> some View {
        Toggle(isOn: .constant(isOn)) { Text(verbatim: label) }
            .toggleStyle(.switch)
            .labelsHidden()
            .tint(Paint.good)
            .disabled(true)
    }

    private func look(_ routine: RoutineInfo) -> Look? {
        guard case .bot(let bot) = routine.action else { return nil }
        return store.looks[bot]
    }

    private func details(_ routine: RoutineInfo, withFailure: Bool = false) -> String {
        var words = [routine.starts, routine.when.map(inALine)].compactMap(\.self)
        if withFailure, routine.switch == .known(.tripped) { words.append("Stopped after repeated failures") }
        return words.joined(separator: " · ")
    }

    private func status(_ routine: RoutineInfo, paused: Bool) -> String {
        switch routine.switch {
        case .known(.on): paused ? "Paused" : "On"
        case .known(.off): "Off"
        case .known(.tripped): "Stopped"
        case .other(let word): inALine(word)
        }
    }
}
