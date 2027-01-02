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
            InlineCardTitle(title: flowing(result?.words ?? detail.card.title), number: detail.card.number)
                .type(.title2).foregroundStyle(Paint.text)
                .accessibilityAddTraits(.isHeader)
                .opensInlineCard()
            Flowing {
                projectLink
                if result == nil {
                    HStack(spacing: Space.xs) {
                        if let standing, let mark = standing.mark, mark != .failed || !hasFailureReason {
                            Symbol(mark).drawn(Space.l)
                                .foregroundStyle(Paint(markOf: standing))
                                .livingMarks(standing == .working)
                                .accessibilityHidden(true)
                        }
                        Text(verbatim: standing?.word ?? inALine(detail.card.shownIn.name))
                    }
                    .type(.subheadline).foregroundStyle(Paint.muted)
                    .frame(minHeight: Space.tap)
                }
                links
            }
        }
    }

    private var hasFailureReason: Bool {
        guard let number = detail.card.run?.number else { return false }
        return seen.store.runs.value?.contains {
            $0.number == number && $0.status == .known(.failed) && $0.error?.isEmpty == false
        } == true
    }

    @ViewBuilder private var projectLink: some View {
        if let project = detail.card.project {
            Opening(place: .project(project), spoken: inALine(project)) {
                Text(verbatim: inALine(project)).underline()
                    .type(.subheadline).foregroundStyle(Paint.text)
                    .frame(minWidth: Space.tap, minHeight: Space.tap, alignment: .leading)
                    .contentShape(.rect)
            }
        }
    }

    @ViewBuilder private var links: some View {
        if let result {
            ResultCaption(result: result, moment: seen.moment).type(.subheadline)
                .frame(minHeight: Space.tap)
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
