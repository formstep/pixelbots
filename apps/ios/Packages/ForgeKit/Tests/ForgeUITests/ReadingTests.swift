import SwiftUI
import Testing

@testable import ForgeText
@testable import ForgeUI
@testable import ForgeWire

/// How a chat is cut into what's laid out at once: each row costs time before
/// anything shows.
@MainActor
@Suite struct Rows {
    private static let marked = """
        **What I did.** The export streams its rows now, five hundred at a time.

        - The header row has `;` too.
        - A name with a semicolon in it is quoted.

        ```rust
        let mut rows = WriterBuilder::new();
        rows.flush();
        ```


        """

    private func rows(_ texts: [String]) -> [ChatRow] {
        let lines = texts.enumerated().map { at, text in
            ChatLine.bots(
                MessageInfo(
                    seq: at, id: "m\(at)", author: "qa", authorKind: .known(.bot), text: text,
                    tsMs: 0),
                earlier: [])
        }
        return ChatRow.all(lines) { line in
            guard case .bots(let message, _) = line else { return nil }
            return Reading(message.text)
        }
    }

    @Test func aLongMessageIsManyRowsAndEachPartIsInOne() {
        let reading = Reading(String(repeating: Self.marked, count: 20))
        #expect(reading.pieces.count > 5)
        #expect(reading.pieces.flatMap(Array.init) == Array(reading.parts.indices))
        #expect(reading.pieces.allSatisfy { $0.count <= 16 })
        #expect(Reading("One line.").pieces == [0..<1])
        #expect(Reading("").pieces == [0..<0], "it still has who wrote it")
    }

    /// Else what you're reading would be made anew as a reply grows.
    @Test func whatIsWrittenAfterThemLeavesTheRowsAsTheyAre() {
        let text = String(repeating: Self.marked, count: 6)
        var before: [Range<Int>] = []
        for length in stride(from: 0, through: text.count, by: 7) {
            let pieces = Reading(String(text.prefix(length)), isWriting: true).pieces
            #expect(pieces.starts(with: before.dropLast()), "\(length)")
            before = pieces
        }
        #expect(before.count > 2)
    }

    @Test func aChatOpensWithTheLastRowsThatFillAScreen() {
        let long = rows(Array(repeating: String(repeating: Self.marked, count: 30), count: 50))
        #expect((1...4).contains(long.count - long.opening), "a part of one message is enough")
        #expect(long[long.opening].line.id == "m49")
        let short = rows(Array(repeating: "Done.", count: 50))
        #expect(short.count - short.opening == 14)
        #expect(rows(["Done.", "Done."]).opening == 0, "all of them don't fill it")
        #expect([ChatRow]().opening == 0)
        // How a run goes changes: what's kept to isn't that.
        var run = RunSummary(
            number: 1, bot: "qa", channel: "all", status: .known(.running),
            standing: .known(.working), createdAtMs: 0, updatedAtMs: 0)
        run.id = "r"
        let going = short + Array(repeating: ChatRow(line: .live(run, isNamed: false)), count: 60)
        #expect(going.opening == short.count - 1)
    }

    /// A pasted log is one bubble, and so one row, with no more in it than a
    /// chat shows. That's enough to open the chat with.
    @Test func aLongMessageOfYoursIsOneRowAndCut() {
        let log = (1...400).map { "10:46:01 INFO row \($0) of the export is written" }
        let text = log.joined(separator: "\n")
        let lines = (0..<3).map { at in
            ChatLine.yours(
                MessageInfo(
                    seq: at, id: "m\(at)", author: "you", authorKind: .known(.you), text: text,
                    tsMs: 0))
        }
        let rows = ChatRow.all(lines) { _ in Reading(text, most: 12_000) }
        #expect(rows.map(\.id) == ["m0", "m1", "m2"])
        #expect(rows.allSatisfy { $0.isFirst && $0.isLast })
        #expect(rows[0].reading?.cutFrom == text.count)
        #expect(rows[0].parts.count < 300 && rows[0].parts == rows[0].reading?.parts.indices)
        #expect(rows.opening == 2)
    }

    @Test func aTextIsReadOnceUntilItChanges() {
        let readings = Readings()
        #expect(readings.of("m", "One", isWriting: true).caret == 0)
        #expect(readings.of("m", "One").caret == nil)
        #expect(readings.of("m", "One two").text == "One two")
        let cut = readings.of("n", "é" + String(repeating: "x", count: 12_000), most: 12_000)
        #expect(cut.cutFrom == 12_001)
        #expect(readings.of("o", String(repeating: "é", count: 12_000), most: 12_000).cutFrom == nil)
    }
}
