import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// A run: whose, for what, how it stands, and each thing it did
/// (docs/spec-ios.md §5.12).
struct RunScreen: View {
    let session: Session
    let store: FactoryStore
    let number: Int
    let tab: Tabs

    @State private var problem: String?
    @Environment(\.isDesk) private var isDesk

    var body: some View {
        let read = store[run: number]
        Page(
            session, store, tab, needs: [.run(number), .runs, .asks, .bots],
            problems: [problem, read.problem], isRead: read.value != nil, hasLead: false,
            alsoReads: { problem = nil }
        ) { seen in
            if let detail = read.value {
                let page = RunPage(detail, listed: listed, store.leader)
                RunHead(run: detail.run, title: page.title, look: seen.looks[detail.run.bot], seen: seen)
            }
        } content: { seen in
            if let detail = read.value {
                let page = RunPage(detail, listed: listed, store.leader)
                body(of: page, detail.run)
            }
        }
    }

    private var listed: RunSummary? { store.runs.value?.first { $0.number == number } }

    @ViewBuilder
    private func body(of page: RunPage, _ run: RunSummary) -> some View {
        VStack(alignment: .leading, spacing: Space.l) {
            if run.standing == .known(.canGoOn), !store.isHere { GoesOnThere() }
            ForEach(page.warnings, id: \.self) { words in
                if isDesk {
                    FailureLine(words: words).padding(.vertical, -Space.m)
                } else {
                    Text(verbatim: words).type(.subheadline).foregroundStyle(Paint.bad)
                        .textSelection(.enabled)
                }
            }
            if !page.facts.isEmpty { Facts(facts: page.facts) }
            RunActions(store: store, run: run, problem: $problem)
        }
        .padding(.top, isDesk ? 0 : Space.l)
        if !isDesk, let card = run.card {
            Opening(place: .card(card), spoken: "Card \(card)") {
                Row(hasLead: false) {
                } main: {
                    RowText(title: Text("Card #\(card, format: .number.grouping(.never))"))
                } tail: {
                    Opens()
                }
            }
        }
        if !page.steps.isEmpty {
            SectionLabel(name: "Steps")
            LazyVStack(alignment: .leading, spacing: Space.s) {
                ForEach(Array(page.steps.enumerated()), id: \.offset) { _, step in
                    StepRow(step: step)
                }
            }
        }
    }
}

private struct RunHead: View {
    let run: RunSummary
    let title: String
    let look: Look?
    let seen: Seen

    @Environment(\.isDesk) private var isDesk

    var body: some View {
        if isDesk {
            #if os(macOS)
                DeskPageHead(
                    title: title, look: look, isLooking: run.standing == .known(.working), hasFace: true
                ) {
                    second
                }
            #endif
        } else {
            phones
        }
    }

    private var phones: some View {
        HStack(alignment: .top, spacing: Space.l) {
            FaceView(
                look: look, pixel: Pixel.page, isLooking: run.standing == .known(.working),
                isAwake: true)
            VStack(alignment: .leading, spacing: Space.xs) {
                Text(verbatim: held(title))
                    .type(.title2)
                    .foregroundStyle(Paint.text)
                    .accessibilityAddTraits(.isHeader)
                second
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.top, Space.xs)
    }

    private var second: some View {
        SecondLineView(
            line: SecondLine(
                .words(inALine(run.bot)), .status(run.state),
                .words(run.isActive ? since : seen.moment.when(run.updatedAtMs))))
    }

    private var since: String {
        seen.lasted(since: run.createdAtMs) ?? seen.moment.when(run.createdAtMs)
    }
}

/// What you can do about a run in the Mac app: stop one that goes on, let one
/// that stopped on its way go on or give it up, and see its card.
struct RunActions: View {
    let store: FactoryStore
    let run: RunSummary
    /// Whether the way to the run is among them, off its own page.
    var opensRun = false
    @Binding var problem: String?

    @Environment(\.isDesk) private var isDesk
    @Environment(Whereabouts.self) private var whereabouts
    @State private var asks = false

    var body: some View {
        #if os(macOS)
            let canAct = store.isHere && !run.hasEnded
            if isDesk, canAct || run.card != nil {
                HStack(spacing: Space.s) {
                    if canAct {
                        Group {
                            if run.canGoOn {
                                Button("Go on") { act { await store.goOn(with: run) } }
                                    .buttonStyle(AnswerStyle(isFirst: true))
                            }
                            Button(run.isActive ? "Stop…" : "Give it up…") { asks = true }
                        }
                        .disabled(!store.isConnected)
                    }
                    if opensRun {
                        Button("See what it did") { whereabouts.push(.run(run.number)) }
                    }
                    if let card = run.card {
                        Button("Open card") { whereabouts.push(.card(card)) }
                            .help(Text(verbatim: "#\(card)"))
                    }
                }
                .buttonStyle(AnswerStyle())
                .confirmationDialog(
                    Text(verbatim: run.isActive ? "Stop \(inALine(run.bot))'s run?" : "Give up \(inALine(run.bot))'s run?"),
                    isPresented: $asks,
                    titleVisibility: .visible
                ) {
                    Button(run.isActive ? "Stop run" : "Give it up", role: .destructive) { act { await store.stop(run) } }
                    Button("Keep it", role: .cancel) {}
                }
            }
        #endif
    }

    private func act(_ act: @escaping @MainActor () async -> String?) {
        Task { problem = await act() }
    }
}

/// `read src/pair.rs`, as its bot did it.
private struct StepRow: View {
    let step: Step

    @Environment(\.measures) private var measures
    @Environment(\.isDesk) private var isDesk

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Space.m) {
            Text(verbatim: step.verb)
                .foregroundStyle(step.isFailed && !isDesk ? Paint.bad : .muted)
                .frame(width: measures.subheadline.size * Fixed.factName, alignment: .leading)
            Text(verbatim: unbroken(step.on))
                .font(measures.mono(.footnote))
                .foregroundStyle(Paint.text)
                .textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading)
            if step.isFailed, isDesk {
                SecondLineView(line: SecondLine(.status(.failed)))
            } else if step.isFailed {
                Text("failed").foregroundStyle(Paint.bad)
            }
        }
        .type(.subheadline)
        // What can be selected would go unheard in a combined one.
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(
            Text(verbatim: "\(step.verb) \(step.on)\(step.isFailed ? ", failed" : "")"))
    }
}

/// Every run there is of the newest, a page of its own.
struct RunsScreen: View {
    let session: Session
    let store: FactoryStore
    let tab: Tabs

    var body: some View {
        Page(
            session, store, tab, needs: [.runs, .bots], problems: [store.runs.problem],
            isRead: store.runs.isSettled
        ) { _ in
        } content: { seen in
            let runs = (store.runs.value ?? []).sorted { $0.number > $1.number }
            if runs.isEmpty { EmptyLine("Nothing has run yet.") }
            ForEach(runs, id: \.number) { run in
                let told = seen.told(
                    run.isActive ? .going(run) : run.status == .known(.failed) ? .failed(run) : .ended(run))
                let spoken = [told.name, told.second?.spoken].compactMap(\.self)
                Opening(place: .run(run.number), spoken: spoken.joined(separator: ", ")) {
                    Row {
                        LeadView(lead: seen.face(run.bot), beside: told.second)
                    } main: {
                        RowText(
                            title: .numbered(told.number, told.title), second: told.second, titleLines: 1)
                    } tail: {
                    }
                }
            }
        }
    }
}
