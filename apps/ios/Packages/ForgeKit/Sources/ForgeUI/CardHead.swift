import ForgeText
import ForgeWire
import SwiftUI

/// A card's title, and where it stands.
struct CardHead: View {
    let card: CardInfo
    /// The cards that start once it's done.
    let then: [Int]
    let looks: Looks
    var showsDependencies = true

    @Environment(\.measures) private var measures
    @Environment(\.hasCardFacts) private var hasFacts

    var body: some View {
        VStack(alignment: .leading, spacing: Space.xs) {
            InlineCardTitle(title: held(inALine(card.title)), number: showsDependencies ? nil : card.number, current: true)
                .type(hasFacts || !showsDependencies ? .title2 : .headline)
                .foregroundStyle(Paint.text)
            if !hasFacts {
                stands
                    .livingMarks(!showsDependencies && card.state == .working)
                    .type(.subheadline)
                    .foregroundStyle(Paint.muted)
            }
        }
        .multilineTextAlignment(.leading)
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.bottom, Space.s)
        .contentShape(.rect)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: spoken))
        .accessibilityAddTraits(.isHeader)
    }

    private var spoken: String {
        let suffix = showsDependencies ? "" : " #\(card.number)"
        return "\(inALine(card.title))\(suffix), \(facts.joined(separator: ", "))"
    }

    /// Its column, who it's for, and what holds it or what it holds.
    private var facts: [String] {
        let who =
            switch card.assignee {
            case .bot(let bot): inALine(bot)
            case .you: "you"
            case .forge: "Pixelbots"
            case .other(let word): inALine(word)
            case nil: "no bot yet"
            }
        if !showsDependencies { return [card.state?.word ?? inALine(card.shownIn.name), who] }
        let waits = (card.waitsFor ?? []).map { "#\($0)" }.joined(separator: ", ")
        let rest = waits.isEmpty ? starts : "waits for \(waits)"
        return [inALine(card.shownIn.name), who, rest].compactMap(\.self)
    }

    /// `then #88 and #91 start`
    private var starts: String? {
        guard let last = then.last else { return nil }
        let first = then.dropLast().map { "#\($0)" }.joined(separator: ", ")
        return first.isEmpty ? "then #\(last) starts" : "then \(first) and #\(last) start"
    }

    private var stands: Text {
        let words = facts.map { Text(verbatim: $0) }
        let first = !showsDependencies && card.state == .working ? Text.status(.working, measures) : words[0]
        let line = words.dropFirst().enumerated().reduce(first) { line, fact in
            guard fact.offset == 0, case .bot(let bot) = card.assignee else {
                return Text("\(line) · \(fact.element)")
            }
            let face = Text.face(looks[bot], measures, in: .subheadline)
            return Text("\(line) · \(face)\u{A0}\(fact.element)")
        }
        return line
    }
}

extension EnvironmentValues {
    /// Whether how a card stands is said beside it, as in the Mac app.
    @Entry var hasCardFacts = false
}
