#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// A card on the Mac: what it asks for and what's said on it, and beside
/// that how it stands. In a narrow window that's in its head, as on the phone.
struct DeskCardPage: View {
    let session: Session
    let store: FactoryStore
    let number: Int

    @State private var hasRoom = true

    var body: some View {
        HStack(alignment: .top, spacing: 0) {
            ChatScreen(session: session, store: store, talk: .card(number))
                .scrollIndicators(.never)
                .frame(maxWidth: Desk.page)
                .environment(\.hasCardFacts, hasRoom)
            if hasRoom, let card = store[card: number].value?.card {
                TimelineView(.periodic(from: .now, by: KeptUp.tick)) { _ in
                    let clock = session.clock
                    CardFacts(
                        store: store, card: card,
                        seen: Seen(
                            store, at: Moment(clock.now(), calendar: clock.calendar),
                            isAway: session.reach != nil))
                }
                .frame(width: Desk.facts, alignment: .leading)
                .padding(.top, Space.m)
                .padding(.leading, Space.xl)
            }
        }
        .frame(maxWidth: .infinity)
        .onGeometryChange(for: Bool.self) { $0.size.width >= Desk.factsFrom } action: { hasRoom = $0 }
        .underDeskHead(title) {}
    }

    private var title: String {
        let project = store[card: number].value?.card.project.map(inALine)
        return [project, "#\(number)"].compactMap(\.self).joined(separator: "  ")
    }
}

/// A card beside its board: the same, narrower, with a way to its own page.
struct DeskCardBeside: View {
    let session: Session
    let store: FactoryStore
    let number: Int
    let close: () -> Void

    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        ChatScreen(session: session, store: store, talk: .card(number))
            .scrollIndicators(.never)
            .safeAreaInset(edge: .top, spacing: 0) {
                HStack(spacing: Space.xs) {
                    Text(verbatim: "#\(number)").type(.subheadline).foregroundStyle(Paint.muted)
                    Spacer()
                    DeskButton(symbol: "arrow.up.left.and.arrow.down.right", spoken: "Open as a page") {
                        whereabouts.push(.card(number))
                    }
                    DeskButton(symbol: "xmark", spoken: "Close", act: close)
                        .keyboardShortcut(.cancelAction)
                }
                .padding(.leading, Space.margin)
                .padding(.trailing, Space.m)
                .frame(height: Desk.head)
                .padding(.bottom, Space.m)
                .background(Paint.canvas)
            }
            .background(Paint.canvas)
            .ignoresSafeArea(.container, edges: .top)
    }
}

/// How it stands, who works on it, and the cards before and after it.
private struct CardFacts: View {
    let store: FactoryStore
    let card: CardInfo
    let seen: Seen

    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.measures) private var measures
    @State private var problem: String?
    @State private var asks = false
    @State private var isGoing = false

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            fact("Status") {
                // That it's being worked on stands under the chat, with how
                // long and the way to stop it.
                if let state = card.state, state != .working {
                    SecondLineView(line: SecondLine(.status(state)))
                } else {
                    Text(verbatim: inALine(card.shownIn.name)).foregroundStyle(Paint.text)
                }
            }
            if store.isHere, let hold = CardHold(card) {
                Button(hold.words) { if hold.question == nil { start(hold) } else { asks = true } }
                    .buttonStyle(AnswerStyle())
                    .disabled(!store.isConnected || isGoing)
                    .confirmationDialog(
                        Text(verbatim: "\(hold.words)?"), isPresented: $asks,
                        titleVisibility: .visible
                    ) {
                        Button(hold.words) { start(hold) }
                        Button("Not now", role: .cancel) {}
                    } message: {
                        if let question = hold.question { Text(verbatim: question) }
                    }
            }
            if let problem {
                Text(verbatim: problem).type(.footnote).foregroundStyle(Paint.text)
            }
            fact("With") {
                HStack(spacing: Space.s) {
                    if case .bot(let bot) = card.assignee {
                        FaceView(look: seen.looks[bot], pixel: Pixel.name)
                    }
                    Text(verbatim: seen.assignee(card.assignee)).foregroundStyle(Paint.text)
                }
            }
            if store.isHere, CardWay.canChoose(card) { way }
            others("Waits for", card.waitsFor ?? [])
            others("Starts next", seen.next(after: card))
            if let run = card.run {
                fact("Last run") {
                    Button { whereabouts.push(.run(run.number)) } label: {
                        Text(verbatim: "#\(run.number)").foregroundStyle(Paint.text)
                    }
                    .buttonStyle(.plain)
                    .hovered()
                }
            }
            fact("Last change") {
                Text(verbatim: seen.moment.when(card.updatedAtMs)).foregroundStyle(Paint.text)
            }
        }
        .type(.subheadline)
        .modifier(KeptUp(store: store, needs: store.isHere && CardWay.canChoose(card) ? [.workflows] : []))
    }

    /// Which workflow it goes through, for one that hasn't begun.
    @ViewBuilder
    private var way: some View {
        let ways = CardWay.ways(store.shelf.workflows.value ?? [])
        if !ways.isEmpty {
            fact("Goes through") {
                Menu {
                    Button("The usual way") { choose(nil) }
                    ForEach(ways, id: \.id) { way in
                        Button { choose(way.id) } label: {
                            Text(verbatim: readable(way.id))
                            Text(verbatim: way.steps.map(readable).joined(separator: ", "))
                        }
                    }
                } label: {
                    DeskChoiceLabel(words: card.workflow.map(readable) ?? "The usual way")
                        .foregroundStyle(Paint.text)
                }
                .menuStyle(.button)
                .buttonStyle(.plain)
                .fixedSize()
                .hovered()
            }
        }
    }

    private func choose(_ workflow: String?) {
        guard workflow != card.workflow else { return }
        Task { problem = await store.set(card, workflow: workflow) }
    }

    private func start(_ hold: CardHold) {
        isGoing = true
        Task {
            problem = await act(hold)
            isGoing = false
        }
    }

    private func act(_ hold: CardHold) async -> String? {
        switch hold {
        case .yes: await store.takeBack(card: card.number)
        case .pause(let flow): await store.set(flow, of: card.number, isPaused: true)
        case .goOn(let flow): await store.set(flow, of: card.number, isPaused: false)
        }
    }

    private func fact(_ name: LocalizedStringKey, @ViewBuilder value: () -> some View) -> some View {
        VStack(alignment: .leading, spacing: Space.xs) {
            Text(name).type(.footnote).foregroundStyle(Paint.muted)
            value()
        }
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder
    private func others(_ name: LocalizedStringKey, _ numbers: [Int]) -> some View {
        if !numbers.isEmpty {
            VStack(alignment: .leading, spacing: Space.xs) {
                Text(name).type(.footnote).foregroundStyle(Paint.muted)
                VStack(alignment: .leading, spacing: Space.s) {
                    ForEach(numbers, id: \.self) { number in
                        let title = seen.title(ofCard: number, in: card.project)
                        Opening(place: .card(number), spoken: title, taller: Space.xs) {
                            Text(verbatim: title)
                                .foregroundStyle(Paint.text)
                                .multilineTextAlignment(.leading)
                        }
                    }
                }
            }
        }
    }
}
#endif
