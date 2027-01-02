import ForgeText
import ForgeWire
import SwiftUI

struct PhoneWorkHead: View {
    let detail: CardDetail
    let seen: Seen
    var result: ResultInfo?
    var original = false

    private var standing: Standing? {
        PhoneProjectWork.standing(detail.card)
    }

    var body: some View {
        let title = flowing(result?.words ?? detail.card.title)
        let number = detail.card.number
        VStack(alignment: .leading, spacing: 0) {
            InlineCardTitle(title: title, number: number, current: original)
                .type(.title2).foregroundStyle(Paint.text)
                .accessibilityAddTraits(.isHeader)
                .accessibilityLabel(Text(verbatim: "\(title) #\(number), original card"), isEnabled: original)
                .opensInlineCard()
            Flowing(verticalSpacing: 0) {
                if let project = detail.card.project {
                    label(inALine(project), opens: .project(project))
                }
                if result == nil { status }
                if let bot {
                    label(inALine(bot), opens: .bot(bot), bot: bot)
                } else if original {
                    label(seen.assignee(detail.card.assignee))
                }
                if original {
                    let name = inALine(detail.card.shownIn.name)
                    if let state = standing, state.word.lowercased() != name.lowercased() {
                        label("Column: \(name)")
                    }
                    label("\(inALine(detail.card.priority.text)) priority")
                }
            }
            .padding(.top, Space.xs)
        }
    }

    private var bot: String? {
        if original {
            if case .bot(let bot) = detail.card.assignee { return bot }
            return nil
        }
        return result?.bot ?? PhoneProjectWork.bot(detail.card)
    }

    private func label(_ words: String, opens place: Place? = nil, bot: String? = nil) -> some View {
        Opening(place: place, spoken: words) {
            HStack(spacing: Space.xs) {
                if let bot { InlineFace(look: seen.looks[bot], face: .subheadline) }
                Text(verbatim: words).underline(place != nil)
            }
            .type(.subheadline).foregroundStyle(place == nil ? Paint.muted : Paint.text)
            .metadataChip(interactive: true)
            .contentShape(.rect)
        }
    }

    private var status: some View {
        let failed = standing?.mark == .failed
        return HStack(spacing: Space.xs) {
            if let standing, let mark = standing.mark, !failed || original || !hasFailureReason {
                Symbol(mark).drawn(Space.l)
                    .foregroundStyle(Paint(markOf: standing))
                    .livingMarks(standing == .working)
                    .accessibilityHidden(true)
            }
            Text(verbatim: standing?.word ?? inALine(detail.card.shownIn.name))
        }
        .type(.subheadline).foregroundStyle(failed ? Paint.bad : Paint.muted)
        .metadataChip(failed: failed, interactive: true)
    }

    private var hasFailureReason: Bool {
        guard let number = detail.card.run?.number else { return false }
        return seen.store.runs.value?.contains {
            $0.number == number && $0.status == .known(.failed) && $0.error?.isEmpty == false
        } == true
    }
}
