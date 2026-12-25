import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// A project's board, or every project's, as one list (docs/spec-ios.md
/// §5.7).
struct BoardScreen: View {
    let session: Session
    let store: FactoryStore

    /// The columns shown whole, once "Show all 37" was tapped.
    @State private var whole: Set<String> = []

    var body: some View {
        let board = store[board: store.openBoard]
        let problems = [
            board.problem, store.boards.problem, store.projects.problem, store.bots.problem,
        ]
        // The bots and the projects say what the lead is called.
        Page(
            session, store, .board,
            needs: [.bots, .projects, .boards, .board(project: store.openBoard)],
            problems: problems,
            isRead: board.value != nil && store.bots.isSettled && store.projects.isSettled
        ) {
            PageName(tab: .board, of: project, choices: choices)
        } content: { seen in
            if let board = board.value {
                if board.cards.isEmpty {
                    if let lead = store.leader.called {
                        EmptyLine("No cards yet. Tell \(lead) what you want built.")
                    } else {
                        EmptyLine("No cards yet.")
                    }
                } else {
                    let columns = BoardList(board).columns
                    let isFirst = problems.allSatisfy { $0 == nil }
                    ForEach(columns) { column in
                        self.column(column, seen, isFirst: isFirst && column.id == columns[0].id)
                    }
                }
            }
        }
        .onChange(of: store.openBoard) { whole = [] }
    }

    /// Whose board it is. None until that's known.
    var project: String? {
        store.openBoard.map(name)
    }

    /// The boards to choose from, when there's more than one.
    var choices: [PageName.Choice] {
        store.openableBoards.map { board in
            PageName.Choice(
                name: name(board), isChosen: board == store.openBoard,
                choose: { store.open(board: board) })
        }
    }

    private func name(_ board: String) -> String {
        board == BoardParams.all ? "All" : inALine(board)
    }

    @ViewBuilder
    private func column(_ column: BoardList.Column, _ seen: Seen, isFirst: Bool) -> some View {
        SectionLabel(name: "\(column.name) \(column.cards.count)", isFirst: isFirst)
        let cards =
            whole.contains(column.id) ? column.cards[...] : column.cards.prefix(column.folded)
        ForEach(cards, id: \.number) { card in
            row(card, seen)
        }
        if cards.count < column.cards.count {
            Button {
                whole.insert(column.id)
            } label: {
                ShowMore(words: "Show all \(column.cards.count)")
            }
            .buttonStyle(.plain)
        }
    }

    private func row(_ card: CardInfo, _ seen: Seen) -> some View {
        let second = seen.second(of: card, amongAll: store.openBoard == BoardParams.all)
        let title = inALine(card.title)
        return Opening(
            place: .card(card.number), spoken: "#\(card.number) \(title), \(second.spoken)"
        ) {
            Row {
                LeadView(lead: seen.lead(of: card))
            } main: {
                RowText(title: .numbered(card.number, title), second: second)
            } tail: {
            }
        }
    }
}

extension Text {
    /// `#62 Export button`, its number muted.
    static func numbered(_ number: Int?, _ title: String) -> Text {
        let title = Text(verbatim: held(title))
        guard let number else { return title }
        return Text("\(Text(verbatim: "#\(number)").foregroundStyle(Paint.muted)) \(title)")
    }
}
