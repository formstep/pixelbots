import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// What the bots do without being asked (docs/spec-ios.md §5.11).
struct RoutinesScreen: View {
    let session: Session
    let store: FactoryStore
    let tab: Tabs

    var body: some View {
        Page(
            session, store, tab, needs: [.routines, .bots], problems: [store.routines.problem],
            isRead: store.routines.isSettled
        ) { _ in
        } content: { seen in
            if let list = store.routines.value {
                if !list.here {
                    EmptyLine("Another Mac runs this factory's routines.")
                } else if let at = list.pausedAtMs {
                    EmptyLine("Routines are paused on your Mac since \(seen.moment.when(at)).")
                }
                if list.routines.isEmpty {
                    EmptyLine("This factory has no routines. Ask a bot for one.")
                }
                ForEach(list.routines, id: \.name) { row($0, seen) }
            }
        }
    }

    private func row(_ routine: RoutineInfo, _ seen: Seen) -> some View {
        let isOn = routine.switch == .known(.on)
        let line = SecondLine(
            isOn ? nil : .status(.of(routine: routine.switch)),
            routine.when.map { .words(inALine($0)) },
            routine.nextMs.map { .words("next \(seen.moment.when($0))") })
        let name = readable(routine.name)
        return Opening(place: .routine(routine.name), spoken: "\(name), \(line.spoken)") {
            Row {
                LeadView(lead: seen.starter(of: routine), beside: line)
            } main: {
                RowText(title: Text(verbatim: name), second: line)
            } tail: {
            }
        }
    }
}

/// A routine: what it does and when, and each time it did.
struct RoutineScreen: View {
    let session: Session
    let store: FactoryStore
    let name: String
    let tab: Tabs

    @Environment(\.isDesk) private var isDesk
    @State private var problem: String?
    @State private var isStarting = false

    var body: some View {
        let list = store.routines
        let routine = list.value?.routines.first { $0.name == name }
        let fires = store[fires: name]
        Page(
            session, store, tab, needs: [.routines, .fires(of: name), .bots],
            problems: [problem, list.problem, fires.problem],
            isRead: list.value != nil, hasLead: false, alsoReads: { problem = nil }
        ) { seen in
            if isDesk {
                #if os(macOS)
                    let bot = routine.flatMap { if case .bot(let bot) = $0.action { bot } else { nil } }
                    DeskPageHead(
                        title: readable(name), look: bot.flatMap { seen.looks[$0] }, hasFace: bot != nil
                    ) {
                        stands(routine)
                    }
                #endif
            } else {
                VStack(alignment: .leading, spacing: Space.xs) {
                    Text(verbatim: readable(name))
                        .type(.title2)
                        .foregroundStyle(Paint.text)
                        .accessibilityAddTraits(.isHeader)
                    stands(routine)
                }
                .padding(.top, Space.xs)
            }
        } content: { seen in
            if let routine {
                VStack(alignment: .leading, spacing: Space.l) {
                    if let told = routine.instruction, !told.allSatisfy(\.isWhitespace) {
                        MarkdownView(text: told, style: isDesk ? .desk : .muted).equatable()
                    }
                    Facts(facts: facts(of: routine, seen))
                    actions(routine)
                }
                .padding(.top, isDesk ? 0 : Space.l)
                history(fires.value ?? [], seen)
            } else {
                EmptyLine("\(readable(name)) isn't there any more.")
            }
        }
    }

    /// Said only of one that isn't on.
    @ViewBuilder
    private func stands(_ routine: RoutineInfo?) -> some View {
        if let routine, routine.switch != .known(.on) {
            SecondLineView(line: SecondLine(.status(.of(routine: routine.switch))))
        }
    }

    private func facts(of routine: RoutineInfo, _ seen: Seen) -> [Fact] {
        routine.facts + (routine.nextMs.map { [Fact("next", seen.moment.when($0))] } ?? [])
    }

    @ViewBuilder
    private func actions(_ routine: RoutineInfo) -> some View {
        #if os(macOS)
            if isDesk, store.isHere {
                let isOn = routine.switch == .known(.on)
                HStack(spacing: Space.s) {
                    Button("Run it now") {
                        isStarting = true
                        Task {
                            problem = await store.start(name)
                            isStarting = false
                        }
                    }
                    .buttonStyle(AnswerStyle(isFirst: true))
                    .disabled(isStarting)
                    Button(isOn ? "Turn it off" : "Turn it on") {
                        Task { problem = await store.set(name, isOn: !isOn) }
                    }
                    .buttonStyle(AnswerStyle())
                }
                .disabled(!store.isConnected)
            }
        #endif
    }

    @ViewBuilder
    private func history(_ fires: [RoutineFire], _ seen: Seen) -> some View {
        if !fires.isEmpty { SectionLabel(name: "History") }
        ForEach(Array(fires.enumerated()), id: \.offset) { _, fire in
            let line = SecondLine(
                fire.standing.map(SecondLine.Part.status), fire.refusal.map(SecondLine.Part.words))
            let when = seen.moment.when(fire.firedAtMs)
            Opening(place: fire.run.map { .run($0.number) }, spoken: "\(when), \(line.spoken)") {
                Row(hasLead: false) {
                } main: {
                    SecondLineView(line: line)
                } tail: {
                    Text(verbatim: when).type(.subheadline).foregroundStyle(Paint.muted)
                }
            }
        }
    }
}
