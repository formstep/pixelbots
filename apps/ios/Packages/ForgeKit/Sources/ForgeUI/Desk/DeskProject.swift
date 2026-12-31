#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// A project: its chat, its cards side by side in their columns, or the files
/// its bots wrote.
struct DeskProject: View {
    let session: Session
    let store: FactoryStore
    let name: String

    enum Side: Hashable { case chat, board, files }

    /// Shown beside the board at first.
    var opensWith: Int?
    @State var side = Side.chat

    /// The card shown beside the board.
    @State private var card: Int?

    var body: some View {
        Group {
            switch side {
            case .chat:
                ChatScreen(session: session, store: store, talk: .project(name))
                    .scrollIndicators(.never)
                    .frame(maxWidth: Desk.page)
                    .frame(maxWidth: .infinity)
            case .board:
                DeskBoard(session: session, store: store, name: name, chosen: $card)
            case .files:
                DeskFiles(session: session, store: store, project: name)
            }
        }
        .underDeskHead(inALine(name)) {
            Picker("Show", selection: $side) {
                Text("Chat").tag(Side.chat)
                Text("Board").tag(Side.board)
                if store.isHere { Text("Files").tag(Side.files) }
            }
            .pickerStyle(.segmented)
            .labelsHidden()
            .fixedSize()
        }
        // The board stays there, so that you go from card to card.
        .inspector(isPresented: showsCard) {
            Group {
                if let card {
                    DeskCardBeside(session: session, store: store, number: card) { self.card = nil }
                        .id(card)
                }
            }
            .inspectorColumnWidth(min: Desk.beside.least, ideal: Desk.beside.ideal, max: Desk.beside.most)
        }
        .onChange(of: side) { card = nil }
        .task { if let opensWith { card = opensWith } }
    }

    private var showsCard: Binding<Bool> {
        Binding(get: { card != nil }, set: { if !$0 { card = nil } })
    }
}

/// The columns side by side, as wide as the window has room for. What's still
/// to do is first, all in one lane: the ready cards, and the backlog under them.
private struct DeskBoard: View {
    let session: Session
    let store: FactoryStore
    let name: String
    @Binding var chosen: Int?

    var body: some View {
        TimelineView(.periodic(from: .now, by: KeptUp.tick)) { _ in
            let clock = session.clock
            let seen = Seen(
                store, at: Moment(clock.now(), calendar: clock.calendar),
                isAway: session.reach != nil)
            if let board = store[board: name].value {
                let lanes = Self.lanes(BoardList(board).columns)
                GeometryReader { room in
                    let rest = room.size.width - 2 * Space.l - CGFloat(lanes.count - 1) * Space.l
                    let wide = max(Desk.lane, rest / CGFloat(max(lanes.count, 1)))
                    ScrollView(.horizontal) {
                        HStack(alignment: .top, spacing: Space.l) {
                            ForEach(lanes, id: \.first?.id) { lane in
                                DeskLane(columns: lane, seen: seen).frame(width: wide)
                            }
                        }
                        .padding(.horizontal, Space.l)
                        .padding(.top, Space.s)
                    }
                    .scrollBounceBehavior(.basedOnSize, axes: .horizontal)
                }
            } else if let problem = store[board: name].problem {
                FailureLine(words: flowing(problem)) { store.retry([.board(project: name)]) }
                    .padding(Space.xl)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(Paint.canvas)
        .environment(\.cardBeside, $chosen)
        .modifier(KeptUp(store: store, needs: [.bots, .projects, .runs, .asks, .board(project: name)]))
    }
}

extension EnvironmentValues {
    /// The card that's shown beside its board.
    @Entry fileprivate var cardBeside = Binding<Int?>.constant(nil)
}

extension DeskBoard {
    fileprivate static func lanes(_ columns: [BoardList.Column]) -> [[BoardList.Column]] {
        let isToDo = { (column: BoardList.Column) in
            [.known(.ready), .known(.backlog)].contains(column.actsAs)
        }
        let toDo = columns.filter(isToDo)
        return (toDo.isEmpty ? [] : [toDo]) + columns.filter { !isToDo($0) }.map { [$0] }
    }
}

/// Columns under each other, which scroll as one.
private struct DeskLane: View {
    let columns: [BoardList.Column]
    let seen: Seen

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: Space.xl) {
                ForEach(columns) { DeskColumn(column: $0, seen: seen) }
            }
            .padding(.bottom, Space.xl)
        }
        .scrollIndicators(.never)
    }
}

private struct DeskColumn: View {
    let column: BoardList.Column
    let seen: Seen

    /// How many show; each click brings as many more.
    @State private var most = Desk.cards

    var body: some View {
        VStack(alignment: .leading, spacing: Space.s) {
            HStack(spacing: Space.s) {
                Text(verbatim: column.name).foregroundStyle(Paint.text)
                Text(verbatim: "\(column.cards.count)").foregroundStyle(Paint.muted)
            }
            .type(.subheadlineSemibold)
            .padding(.horizontal, Space.m)
            .padding(.bottom, Space.xs)
            .accessibilityElement(children: .combine)
            .accessibilityAddTraits(.isHeader)
            let shown = column.first(most)
            ForEach(shown, id: \.number) { DeskCard(card: $0, seen: seen) }
            let left = column.cards.count - shown.count
            if left > 0 || most > Desk.cards {
                Button {
                    withAnimation(Motion.fade) { most = left > 0 ? most + Desk.cards : Desk.cards }
                } label: {
                    Text(verbatim: left > 0 ? "Show \(min(left, Desk.cards)) more" : "Show fewer")
                        .type(.subheadline)
                        .foregroundStyle(Paint.muted)
                }
                .buttonStyle(DeskRowStyle())
                .fixedSize()
                .padding(.leading, Desk.rowIn)
            }
        }
    }
}

/// What it is, whose it is, and how it stands; the same in every column. One
/// that waits for you has an outline.
private struct DeskCard: View {
    let card: CardInfo
    let seen: Seen

    @State private var isOver = false
    @Environment(\.cardBeside) private var chosen

    var body: some View {
        let title = inALine(card.title)
        let isChosen = chosen.wrappedValue == card.number
        let shape = RoundedRectangle(cornerRadius: Corner.box)
        // A second click on it puts it away.
        Button { chosen.wrappedValue = isChosen ? nil : card.number } label: {
            VStack(alignment: .leading, spacing: Space.s) {
                Text(verbatim: title)
                    .type(.subheadlineSemibold)
                    .foregroundStyle(Paint.text)
                    .multilineTextAlignment(.leading)
                stands
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(Space.m)
            .background(isOver || isChosen ? Paint.raised : .panel, in: shape)
            .overlay {
                if isChosen {
                    shape.strokeBorder(Paint.text, lineWidth: Space.hair)
                } else if card.waitsForYou {
                    shape.strokeBorder(Paint.edge, lineWidth: Space.hair)
                }
            }
            .contentShape(shape)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(
            Text(verbatim: "#\(card.number) \(title), \(seen.second(of: card).spoken)"))
        .accessibilityAddTraits(isChosen ? .isSelected : [])
        .onHover { isOver = $0 }
        .animation(Desk.quick, value: isOver)
    }

    /// `(face) developer        ● working`
    private var stands: some View {
        HStack(spacing: Space.s) {
            if case .bot(let bot) = card.assignee {
                FaceView(look: seen.looks[bot], pixel: Pixel.name)
            }
            Text(verbatim: seen.assignee(card.assignee))
            Spacer(minLength: Space.xs)
            if card.waitsFor?.isEmpty == false {
                Text("waits")
            } else if let state = card.state {
                SecondLineView(line: SecondLine(.status(state))).fixedSize()
            }
        }
        .type(.footnote)
        .foregroundStyle(Paint.muted)
        .lineLimit(1)
    }
}
#endif
