import ForgeText
import ForgeWire
import SwiftUI

struct PhoneWorkHead: View {
    let detail: CardDetail
    let seen: Seen
    var result: ResultInfo?

    private var standing: Standing? {
        let card = detail.card
        if let state = card.state { return state }
        return card.shownIn.actsAs == .known(.done) ? .done : nil
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Space.s) {
            if result?.tainted == true { PhoneResultWarning() }
            if result == nil {
                HStack(spacing: Space.m) {
                    HStack(spacing: Space.xs) {
                        Symbol.brief.drawn(Space.l).accessibilityHidden(true)
                        Text(verbatim: "#\(detail.card.number)")
                    }
                    .padding(.horizontal, Space.s)
                    .padding(.vertical, Space.xs)
                    .background(Paint.panel, in: .capsule)
                    if let standing, let mark = standing.mark {
                        Symbol(mark).drawn(Space.l)
                            .foregroundStyle(Paint(markOf: standing))
                            .livingMarks(standing == .working)
                            .accessibilityHidden(true)
                    }
                    Text(verbatim: standing?.word ?? inALine(detail.card.shownIn.name))
                }
                .type(.subheadline).foregroundStyle(Paint.muted)
            }
            Text(verbatim: flowing(result?.words ?? detail.card.title))
                .type(result == nil ? .headline : .title2).foregroundStyle(Paint.text)
                .accessibilityAddTraits(.isHeader)
            ViewThatFits(in: .horizontal) {
                HStack(spacing: Space.s) { links }
                VStack(alignment: .leading, spacing: Space.s) { links }
            }
            if let warning = detail.titleWarning { WarningLine(words: warning) }
        }
        .padding(.bottom, Space.s)
    }

    @ViewBuilder private var links: some View {
        if let project = detail.card.project {
            Opening(place: .project(project), spoken: inALine(project)) {
                Text(verbatim: inALine(project)).underline()
                    .type(.subheadline).foregroundStyle(Paint.text)
                    .frame(minWidth: Space.tap, minHeight: Space.tap, alignment: .leading)
                    .contentShape(.rect)
            }
        }
        if let result {
            Text(verbatim: ResultCaption(result, at: seen.moment).words).type(.subheadline).foregroundStyle(Paint.muted)
        }
        if let bot = result?.bot ?? PhoneProjectWork.bot(detail.card) {
            Opening(place: .bot(bot), spoken: inALine(bot)) {
                HStack(spacing: Space.xs) {
                    InlineFace(look: seen.looks[bot], face: .subheadline)
                    Text(verbatim: inALine(bot)).underline()
                }
                .type(.subheadline).foregroundStyle(Paint.text)
                .frame(minWidth: Space.tap, minHeight: Space.tap)
                .contentShape(.rect)
            }
        }
    }
}
