import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// A project's board as one list (docs/spec-ios.md §5.7).
struct BoardScreen: View {
    let session: Session
    let store: FactoryStore

    /// The columns shown whole, once "Show all 37" was tapped.
    @State private var whole: Set<String> = []

    private var needs: Set<Need> {
        [.bots, .boards, .board(project: store.openBoard)]
    }

    var body: some View {
        page
            .navigationTitle(Text(verbatim: title))
            .toolbarTitleMenu { menu }
            .onChange(of: store.openBoard) { whole = [] }
    }

    var page: Page<some View> {
        let board = store[board: store.openBoard]
        let problems = [board.problem, store.boards.problem, store.bots.problem]
        return Page(session, store, needs: needs, problems: problems) { seen in
            if let board = board.value {
                if board.cards.isEmpty {
                    EmptyLine("No cards yet. Tell a bot what you want built.")
                } else {
                    let columns = BoardList(board).columns
                    ForEach(columns) { column in
                        self.column(column, seen, isFirst: column.id == columns.first?.id)
                    }
                }
            } else if board.problem == nil, session.reach == nil {
                Skeleton(hasLead: false)
            }
        }
    }

    /// The board's name, once it's known which one forged shows.
    var title: String {
        let isKnown = store.openBoard != nil || store[board: nil].value != nil
        return isKnown ? boardName(store.openBoard) : ""
    }

    @ViewBuilder private var menu: some View {
        let boards = store.openableBoards
        if boards.count > 1 {
            ForEach(boards, id: \.self) { project in
                let isOpen = Binding(
                    get: { project == store.openBoard },
                    set: { _ in store.open(board: project) })
                Toggle(isOn: isOpen) { Text(verbatim: boardName(project)) }
            }
        }
    }

    @ViewBuilder
    private func column(_ column: BoardList.Column, _ seen: Seen, isFirst: Bool) -> some View {
        Heading(name: column.name, count: column.cards.count)
            .padding(.top, isFirst ? Space.s : Space.xxxl)
            .padding(.bottom, Space.xs)
        let cards =
            whole.contains(column.id) ? column.cards[...] : column.cards.prefix(column.folded)
        ForEach(cards, id: \.number) { card in
            row(card, seen, isLast: card.number == cards.last?.number)
        }
        if cards.count < column.cards.count {
            let words = "Show all \(column.cards.count)"
            Button {
                whole.insert(column.id)
            } label: {
                ShowMore(words: words)
            }
            .buttonStyle(.plain)
        }
    }

    private func row(_ card: CardInfo, _ seen: Seen, isLast: Bool) -> some View {
        let second = seen.second(of: card)
        let title = inALine(card.title)
        return Opening(
            place: .card(card.number), spoken: "#\(card.number) \(title), \(second.spoken)"
        ) {
            Row(hasLead: false, isLast: isLast) {
            } main: {
                Text.numbered(card.number, title)
                    .font(Typeface.body)
                    .foregroundStyle(Paint.text)
                SecondLineView(line: second)
            } tail: {
                Opens()
            }
        }
    }
}

extension Text {
    /// `#62 Export button`, its number muted.
    static func numbered(_ number: Int?, _ title: String) -> Text {
        let title = Text(verbatim: title)
        guard let number else { return title }
        return Text("\(Text(verbatim: "#\(number)").foregroundStyle(Paint.muted)) \(title)")
    }
}
