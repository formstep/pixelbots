import ForgeText
import ForgeWire
import SwiftUI

/// A card's title, and where it stands.
struct CardHead: View {
    let card: CardInfo
    /// The card that starts once it's done.
    let then: Int?
    let leader: Leader
    let sparks: Sparks

    @Environment(\.measures) private var measures

    var body: some View {
        VStack(alignment: .leading, spacing: Space.xs) {
            Text(verbatim: held(inALine(card.title)))
                .type(.headline)
                .foregroundStyle(Paint.text)
            stands
                .type(.subheadline)
                .foregroundStyle(Paint.muted)
        }
        .multilineTextAlignment(.leading)
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.bottom, Space.s)
        .contentShape(.rect)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: "\(inALine(card.title)), \(facts.joined(separator: ", "))"))
        .accessibilityAddTraits(.isHeader)
    }

    /// Its column, who it's for, and what holds it or what it holds.
    private var facts: [String] {
        let who =
            switch card.assignee {
            case .bot(let bot): leader.shown(bot)
            case .you: "you"
            case .forge: "Forge"
            case .other(let word): inALine(word)
            case nil: "no bot yet"
            }
        let waits = (card.waitsFor ?? []).map { "#\($0)" }.joined(separator: ", ")
        let rest = waits.isEmpty ? then.map { "then #\($0) starts" } : "waits for \(waits)"
        return [inALine(card.shownIn.name), who, rest].compactMap(\.self)
    }

    private var stands: Text {
        let words = facts.map { Text(verbatim: $0) }
        let line = words.dropFirst().enumerated().reduce(words[0]) { line, fact in
            guard fact.offset == 0, case .bot(let bot) = card.assignee else {
                return Text("\(line) · \(fact.element)")
            }
            let spark = Text.spark(sparks[bot], measures, in: .subheadline)
            return Text("\(line) · \(spark)\u{A0}\(fact.element)")
        }
        return line
    }
}
