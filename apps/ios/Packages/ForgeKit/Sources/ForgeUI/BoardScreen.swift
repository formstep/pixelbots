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

    var body: some View {
        let board = store[board: store.openBoard]
        let problems = [board.problem, store.boards.problem, store.bots.problem]
        Page(
            session, store, .board, needs: [.bots, .boards, .board(project: store.openBoard)],
            problems: problems, isRead: board.value != nil
        ) {
            PageName(tab: .board, of: project, choices: choices)
        } content: { seen in
            if let board = board.value {
                if board.cards.isEmpty {
                    EmptyLine("No cards yet. Tell a bot what you want built.")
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

    /// The project whose board it is. None until that's known.
    var project: String? {
        store.openBoard.map(inALine)
    }

    /// The boards to choose from, when there's more than one.
    var choices: [PageName.Choice] {
        let projects = store.openableBoards.compactMap(\.self)
        guard projects.count > 1 else { return [] }
        return projects.map { project in
            PageName.Choice(
                name: inALine(project), isChosen: project == store.openBoard,
                choose: { store.open(board: project) })
        }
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
        let second = seen.second(of: card)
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
