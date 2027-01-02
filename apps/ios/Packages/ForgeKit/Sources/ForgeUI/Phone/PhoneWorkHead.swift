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
        VStack(alignment: .leading, spacing: Space.s) {
            InlineCardTitle(title: title, number: number, current: original)
                .type(.title2).foregroundStyle(Paint.text)
                .accessibilityAddTraits(.isHeader)
                .accessibilityLabel(Text(verbatim: "\(title) #\(number), original card"), isEnabled: original)
                .opensInlineCard()
            Flowing {
                if let project = detail.card.project {
                    field("Project", inALine(project), opens: .project(project))
                }
                if let result {
                    botField("Completed by", result.bot)
                } else {
                    status
                    if case .bot(let bot) = detail.card.assignee {
                        botField("Assigned to", bot)
                    } else {
                        field("Assigned to", seen.assignee(detail.card.assignee))
                    }
                }
                if original {
                    let name = inALine(detail.card.shownIn.name)
                    if let state = standing, state.word.lowercased() != name.lowercased() {
                        field("Column", name)
                    }
                    field("Priority", inALine(detail.card.priority.text))
                }
            }
        }
    }

    private func field(_ name: String, _ words: String, opens place: Place? = nil) -> some View {
        chip(name, words, opens: place) {
            Text(verbatim: words).underline(place != nil)
        }
    }

    private func botField(_ name: String, _ bot: String) -> some View {
        chip(name, inALine(bot), opens: .bot(bot)) {
            PhoneBotName(bot: bot, looks: seen.looks, linked: true)
        }
    }

    private func chip(
        _ name: String, _ words: String, opens place: Place? = nil, failed: Bool = false,
        @ViewBuilder value: () -> some View
    ) -> some View {
        let content = value()
        return Opening(place: place, spoken: "\(name): \(words)") {
            VStack(alignment: .leading, spacing: Space.xs) {
                Text(verbatim: name).type(.caption).foregroundStyle(Paint.muted)
                content.type(.subheadline).foregroundStyle(failed ? Paint.bad : Paint.text)
            }
            .metadataChip(failed: failed, labeled: true)
            .contentShape(.rect)
        }
    }

    private var status: some View {
        let state = standing
        let words = state?.word ?? inALine(detail.card.shownIn.name)
        let mark = state?.mark.map(Symbol.init) ?? fallbackMark
        return chip("Status", words, failed: state?.mark == .failed) {
            HStack(spacing: Space.xs) {
                mark.drawn(Space.l)
                    .foregroundStyle(state.map { Paint(markOf: $0) } ?? Paint.muted)
                    .livingMarks(state == .working)
                    .accessibilityHidden(true)
                Text(verbatim: words)
            }
        }
    }

    private var fallbackMark: Symbol {
        switch detail.card.standing {
        case .known(.waitsForCards), .known(.waitsForClaude): .tooMany
        case .known(.needsABot): .noBot
        default: .projects
        }
    }
}
