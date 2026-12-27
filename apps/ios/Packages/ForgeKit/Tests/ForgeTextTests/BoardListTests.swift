import Testing

@testable import ForgeText
@testable import ForgeWire

private func card(
    _ number: Int, _ column: CardColumn, updated: Int = 0,
    priority: Word<CardPriority> = .known(.normal),
    waitsFor: [Int] = [], run: RunStatus? = nil
) -> CardInfo {
    CardInfo(
        number: number, column: .known(column), title: "x", priority: priority,
        updatedAtMs: updated,
        run: run.map { CardRun(number: 1, bot: "qa", status: .known($0)) }, waitsFor: waitsFor)
}

private func columns(_ words: CardColumn...) -> [BoardColumn] {
    words.map { BoardColumn(column: ColumnInfo(.known($0))) }
}

/// What goes on first, then the backlog, and what's done last. A column with
/// no card in it isn't there.
@Test func aBoardIsItsColumnsWithWhatGoesOnFirst() {
    let cards = [
        card(64, .backlog), card(65, .backlog), card(58, .done), card(61, .inProgress),
        card(63, .ready),
    ]
    let list = BoardList(
        BoardInfo(columns: columns(.backlog, .done, .ready, .inProgress, .review), cards: cards))
    #expect(list.columns.map(\.name) == ["Ready", "In progress", "Backlog", "Done"])
    #expect(list.columns.map { $0.cards.map(\.number) } == [[63], [61], [64, 65], [58]])
    #expect(BoardList(BoardInfo(columns: columns(.ready), cards: [])).columns.isEmpty)
}

@Test func aColumnThatActsAsDoneShowsItsNewestFive() {
    var sent = ColumnInfo(.known(.done))
    (sent.id, sent.name) = ("sent", "Sent")
    let place = BoardColumn(column: sent)
    let cards = (1...37).map { number in
        var card = card(number, .done, updated: number == 3 ? 99 : number)
        card.place = place
        return card
    }
    let list = BoardList(BoardInfo(columns: [place], cards: cards))
    let column = list.columns[0]
    #expect(column.cards.count == 37)
    #expect(column.folded.map(\.number) == [3, 37, 36, 35, 34])
}

/// The backlog in the order you gave it, and nothing that's going on.
@Test(arguments: [CardColumn.backlog, .ready, .inProgress, .review])
func onlyTheBacklogAndWhatsDoneShowFive(column: CardColumn) {
    let list = { (count: Int) in
        let cards = (1...count).map { card($0, column, updated: $0) }
        return BoardList(BoardInfo(columns: columns(column), cards: cards)).columns[0]
    }
    let shown = list(23).folded.map(\.number)
    #expect(shown == Array(1...(column == .backlog ? 5 : 23)))
    #expect(list(5).folded.count == 5)
}

@Test func aFinishedCardIsNeverFoldedAway() {
    let cards = (1...9).map { card($0, .backlog, run: $0 == 8 ? .completed : nil) }
    let shown = BoardList(BoardInfo(columns: columns(.backlog), cards: cards)).columns[0]
    #expect(shown.folded.map(\.number) == [1, 2, 3, 4, 5, 8])
}

@Test(arguments: [CardColumn.backlog, .done])
func aCardThatAsksYouIsNeverFoldedAway(column: CardColumn) {
    let cards = (1...9).map { number in
        card(number, column, updated: -number, run: [2, 8].contains(number) ? .waiting : nil)
    }
    let shown = BoardList(BoardInfo(columns: columns(column), cards: cards)).columns[0]
    #expect(shown.folded.map(\.number) == [1, 2, 3, 4, 5, 8], "and once")
    #expect(shown.cards.count == 9)
}

@Test func noCardIsLostWithItsColumn() {
    let list = BoardList(
        BoardInfo(columns: columns(.ready), cards: [card(1, .review)]))
    #expect(list.columns.map(\.name) == ["Review"])
}

@Test func aCardSaysHowItStandsAndWhatHoldsIt() {
    #expect(card(1, .done, run: .completed).standing == nil, "its column says so")
    #expect(card(1, .done, run: .failed).standing?.word == "failed")
    for column in [CardColumn.backlog, .ready, .inProgress, .review] {
        #expect(card(1, column, run: .completed).standing == .finished, "\(column)")
        // What it waits for says more, until it's at work again.
        let held = [CardColumn.backlog, .ready].contains(column)
        #expect((card(1, column, waitsFor: [2], run: .completed).standing == nil) == held)
        #expect(card(1, column, waitsFor: [2], run: .running).standing == .working)
    }
    #expect(card(1, .review, run: .failed).standing?.word == "failed")
    #expect(card(1, .ready).standing == nil)
    #expect(card(1, .ready, waitsFor: [61, 60]).notes == ["waits for #61, #60"])
    #expect(card(1, .ready, priority: .known(.urgent)).notes == ["urgent"])
    #expect(card(1, .ready, priority: .known(.low)).notes == [])
    #expect(card(1, .ready, priority: .other("someday")).notes == ["someday"])
}
