import Testing

@testable import ForgeUI
@testable import ForgeWire

struct ChatPageTests {
    @Test func historyHasBoundedGroupsInReadingOrder() {
        let rows = rows(0..<10_000)
        let pages = ChatPage.all(rows[...])
        #expect(pages.allSatisfy { (1...8).contains($0.rows.count) })
        #expect(pages.flatMap(\.rows).map(\.id) == rows.map(\.id))
        #expect(Set(pages.map(\.id)).count == pages.count)
        #expect(ChatPage.all(rows[0..<0]).isEmpty)
    }

    @Test func prependingHistoryKeepsExistingGroupIdentitiesAndTargets() {
        let initial = rows(100..<137)
        let before = ChatPage.all(initial[...])
        let all = rows(0..<100) + initial
        let after = ChatPage.all(all[...])
        #expect(after.suffix(before.count).map(\.id) == before.map(\.id))
        // A direct group identity can be found before any of its rows has
        // been laid out, then the actual message is the second destination.
        let target = initial[10].id
        #expect(before.first { $0.rows.contains { $0.id == target } }?.id
                == after.first { $0.rows.contains { $0.id == target } }?.id)
        #expect(after.last?.rows.map(\.id) == before.last?.rows.map(\.id))
    }

    @Test func anOversizedRowStillMakesProgressAndStandsAlone() {
        let rows = [ChatRow(line: .day("before")), row("large", height: 47),
                    ChatRow(line: .day("after"))]
        let pages = ChatPage.all(rows[...])
        #expect(pages.map { $0.rows.map(\.id) } == [["day before"], ["large"], ["day after"]])
        #expect(pages.map(\.id) == rows.map { .history($0.id) })
    }

    @Test func mixedHeightsStopAtTheLineBudgetIncludingTheExactBoundary() {
        // Use a nonzero slice index; forty lines fit exactly, the next row
        // must start the older group even though fewer than eight fit.
        let rows = [row("outside", height: 2), row("a", height: 10),
                    row("b", height: 10), row("c", height: 20),
                    row("d", height: 10), row("e", height: 30)]
        let pages = ChatPage.all(rows[1...])
        #expect(pages.map { $0.rows.map(\.id) } == [["a", "b", "c"], ["d", "e"]])
        #expect(pages.map(\.id) == [.history("c"), .history("e")])
    }

    @Test func prependingMixedHeightsKeepsTheExistingGroupEnds() {
        let initial = [row("a", height: 12), row("b", height: 20),
                       row("c", height: 20), row("d", height: 47),
                       row("e", height: 18), row("f", height: 22)]
        let before = ChatPage.all(initial[...])
        let all = rows(0..<31) + initial
        let after = ChatPage.all(all[...])
        #expect(before.map(\.id) == [.history("a"), .history("c"), .history("d"), .history("f")])
        #expect(after.suffix(before.count).map(\.id) == before.map(\.id))
        #expect(after.suffix(before.count - 1).map { $0.rows.map(\.id) }
                == before.dropFirst().map { $0.rows.map(\.id) })
        for row in initial {
            #expect(before.first { $0.rows.contains { $0.id == row.id } }?.id
                    == after.first { $0.rows.contains { $0.id == row.id } }?.id)
        }
    }

    /// In one view it would be many times as high as SwiftUI guesses.
    @Test func aHighBubbleIsLaidOutInPieces() throws {
        let words = (1...300).map { "Line \($0) of what you wrote." }.joined(separator: "\n\n")
        let long = yours("long", words)
        #expect(long.map(\.isFirst) == long.indices.map { $0 == 0 })
        #expect(long.map(\.isLast) == long.indices.map { $0 == long.count - 1 })
        let pages = ChatPage.all(([row("before", height: 3)] + long + [row("after", height: 3)])[...])
        #expect(pages.allSatisfy { $0.rows.reduce(0) { $0 + $1.leastHeight } <= ChatPage.highest })
        #expect(Set(pages.map(\.id)).count == pages.count)
        let pieces = pages.flatMap(\.rows).filter(\.line.isYours)
        #expect(pieces.count > 5 && pieces.first?.id == "long")
        #expect(pieces.flatMap { Array($0.parts) } == Array(try #require(long[0].reading).parts.indices))
        // A jump goes to where it begins, and to no other piece.
        let order = ChatOrder(pages, description: [], isYours: false)
        #expect(order.yours == ["long"])
        #expect(order.later == Set(pieces.dropFirst().map(\.id)))
        #expect(order.rows == ["before"] + pieces.map(\.id) + ["after"])
    }

    @Test func aBubbleNoHigherThanAGroupStaysWhole() {
        let list = { (count: Int) in Array(repeating: "- Milk", count: count).joined(separator: "\n") }
        #expect(yours("m", list(ChatPage.highest)).map(\.id) == ["m"])
        #expect(yours("m", list(ChatPage.highest + 1)).count > 1)
    }

    @Test func aHighDescriptionOfYoursBeginsOnce() {
        let order = ChatOrder([], description: ["card", "card 1", "card 2"], isYours: true)
        #expect(order.yours == ["card"] && order.later == ["card 1", "card 2"])
    }

    /// SwiftUI holds the top of the group you read. Rows that came into it
    /// from above would push yours down.
    @Test func aPrependNeverFillsAGroupThatIsThereAlready() {
        let day = ChatRow(line: .day("Today"))
        let initial = (51...62).map { row("m\($0)", height: 3) }
        let older = (1...50).map { row("m\($0)", height: 3) }
        let before = ChatPage.all(([day] + initial)[...], starts: ["m51"])
        #expect(before.map { $0.rows.count } == [1, 4, 8], "the day moves up with what comes before")
        let after = ChatPage.all(([day] + older + initial)[...], starts: ["m1", "m51"])
        #expect(after.suffix(2).map { $0.rows.map(\.id) } == before.suffix(2).map { $0.rows.map(\.id) })
        #expect(after.suffix(2).map(\.id) == before.suffix(2).map(\.id))
        #expect(Set(after.map(\.id)).count == after.count)
        #expect(after.flatMap(\.rows).map(\.id) == ([day] + older + initial).map(\.id))
    }

    private func row(_ id: String, height: Int) -> ChatRow {
        ChatRow(line: .forges(MessageInfo(
            seq: 0, id: id, author: "forge", authorKind: .known(.forge),
            text: String(repeating: "x", count: (height - 2) * 60), tsMs: 0)))
    }

    private func yours(_ id: String, _ words: String) -> [ChatRow] {
        let message = MessageInfo(
            seq: 0, id: id, author: "you", authorKind: .known(.you), text: words, tsMs: 0)
        return ChatRow.all([.yours(message)]) { _ in Reading(words) }
    }

    private func rows(_ range: Range<Int>) -> [ChatRow] {
        range.map { ChatRow(line: .day("\($0)")) }
    }
}
