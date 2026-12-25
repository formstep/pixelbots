import Testing

@testable import ForgeText
@testable import ForgeWire

private func card(
    _ number: Int, _ column: CardColumn, updated: Int = 0,
    priority: Word<CardPriority> = .known(.normal),
    waitsFor: [Int] = [], run: RunStatus? = nil
) -> CardInfo {
    CardInfo(
        number: number, project: "shop", column: .known(column), title: "x", priority: priority,
        updatedAtMs: updated,
        run: run.map { CardRun(number: 1, bot: "qa", status: .known($0)) }, waitsFor: waitsFor)
}

private func columns(_ words: CardColumn...) -> [BoardColumn] {
    words.map { BoardColumn(column: ColumnInfo(.known($0))) }
}

@Test func aBoardIsItsColumnsInItsOwnOrder() {
    let cards = [card(64, .backlog), card(65, .backlog), card(58, .done)]
    let list = BoardList(
        BoardInfo(project: "shop", columns: columns(.backlog, .review, .done), cards: cards))
    #expect(list.columns.map(\.name) == ["Backlog", "Review", "Done"])
    #expect(list.columns.map { $0.cards.map(\.number) } == [[64, 65], [], [58]])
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
    let list = BoardList(BoardInfo(project: "shop", columns: [place], cards: cards))
    let column = list.columns[0]
    #expect(column.cards.count == 37)
    #expect(column.cards.prefix(column.folded).map(\.number) == [3, 37, 36, 35, 34])
}

@Test func noCardIsLostWithItsColumn() {
    let list = BoardList(
        BoardInfo(project: "shop", columns: columns(.ready), cards: [card(1, .review)]))
    #expect(list.columns.map(\.name) == ["Ready", "Review"])
}

@Test func aCardSaysHowItStandsAndWhatHoldsIt() {
    #expect(card(1, .done, run: .completed).standing == nil, "its column says so")
    #expect(card(1, .review, run: .failed).standing?.word == "failed")
    #expect(card(1, .ready).standing == nil)
    #expect(card(1, .ready, waitsFor: [61, 60]).notes == ["waits for #61, #60"])
    #expect(card(1, .ready, priority: .known(.urgent)).notes == ["urgent"])
    #expect(card(1, .ready, priority: .known(.low)).notes == [])
    #expect(card(1, .ready, priority: .other("someday")).notes == ["someday"])
}
