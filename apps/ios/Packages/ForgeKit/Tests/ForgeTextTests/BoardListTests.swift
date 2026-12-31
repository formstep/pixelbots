import Testing

@testable import ForgeText
@testable import ForgeWire

private func card(
    _ number: Int, _ column: CardColumn, updated: Int = 0,
    priority: Word<CardPriority> = .known(.normal),
    waitsFor: [Int] = [], standing: Stands? = nil
) -> CardInfo {
    CardInfo(
        number: number, column: .known(column), title: "x", priority: priority,
        updatedAtMs: updated, standing: standing.map(Word.known), waitsFor: waitsFor)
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

@Test(arguments: [CardColumn.backlog, .done], Stands.allCases)
func aCardThatWaitsForYouIsNeverFoldedAway(column: CardColumn, standing: Stands) {
    let cards = (1...9).map { number in
        card(number, column, updated: -number, standing: [2, 8].contains(number) ? standing : nil)
    }
    let shown = BoardList(BoardInfo(columns: columns(column), cards: cards)).columns[0]
    let waits: [Stands] = [.asksYou, .finished, .didntComeIn, .canGoOn, .notStarting]
    #expect(
        shown.folded.map(\.number) == [1, 2, 3, 4, 5] + (waits.contains(standing) ? [8] : []),
        "and once")
    #expect(shown.cards.count == 9)
}

/// The Mac app shows a few and more at each click.
@Test func aColumnsFirstCardsKeepWhatWaitsForYou() throws {
    let cards = (1...9).map { card($0, .inProgress, standing: $0 == 8 ? .asksYou : nil) }
    let list = BoardList(BoardInfo(columns: columns(.inProgress), cards: cards))
    let column = try #require(list.columns.first)
    #expect(column.first(3).map(\.number) == [1, 2, 3, 8])
    #expect(column.first(20).count == 9)
}

@Test func noCardIsLostWithItsColumn() {
    let list = BoardList(
        BoardInfo(columns: columns(.ready), cards: [card(1, .review)]))
    #expect(list.columns.map(\.name) == ["Review"])
}

@Test func aCardSaysWhatHoldsIt() {
    #expect(card(1, .ready, waitsFor: [61, 60]).notes == ["waits for #61, #60"])
    #expect(card(1, .ready, priority: .known(.urgent)).notes == ["urgent"])
    #expect(card(1, .ready, priority: .known(.low)).notes == [])
    #expect(card(1, .ready, priority: .other("someday")).notes == ["someday"])
}

@Test func onlyWhatsOnItsWayIsHeldBack() {
    let held = { (standing: Stands?, status: CardWorkflowRun.Status?, youPaused: Bool) in
        var its = card(85, .review, standing: standing)
        its.workflowRun = status.map {
            CardWorkflowRun(number: 7, status: .known($0), youPaused: youPaused)
        }
        return CardHold(its).map { $0.question == nil ? $0.words : "\($0.words)?" }
    }
    #expect(held(.comingIn, nil, false) == "Take back your yes")
    #expect(held(.working, .running, false) == "Pause")
    #expect(held(.paused, .paused, true) == "Go on")
    #expect(held(.asksYou, .paused, false) == "Try again?", "it costs something, so it's asked first")
    for status in [CardWorkflowRun.Status.waitingGate, .completed, .failed, .cancelled] {
        #expect(held(.asksYou, status, false) == nil)
    }
    #expect(held(.working, nil, false) == nil)
}
