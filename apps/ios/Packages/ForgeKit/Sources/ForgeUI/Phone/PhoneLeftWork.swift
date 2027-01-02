import ForgeStore
import ForgeText
import SwiftUI

/// Work that needs a look without an ask. The phone cannot resume it.
struct PhoneLeftWork: View {
    let left: LeftRun
    let store: FactoryStore
    let seen: Seen
    @Environment(\.promptQuestionQueue) private var questionQueue

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            HStack(alignment: .top, spacing: Space.m) {
                FaceView(look: seen.looks[left.run.bot], pixel: Pixel.row).padding(.top, Space.xs)
                VStack(alignment: .leading, spacing: Space.xs) {
                    Text(verbatim: left.head).type(.headline).foregroundStyle(Paint.text)
                        .accessibilityAddTraits(.isHeader)
                    let number = left.run.card
                    let title = number.map { left.title == "Card #\($0)" ? "Card" : left.title } ?? left.title
                    InlineCardTitle(title: title, number: number)
                        .type(.subheadline).foregroundStyle(Paint.muted)
                        .opensInlineCard()
                    Text(verbatim: seen.moment.when(left.run.updatedAtMs))
                        .type(.footnote).foregroundStyle(Paint.muted)
                        .metadataChip(onPanel: true)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                if let questionQueue { QuestionControls(queue: questionQueue) }
            }
            Text(verbatim: left.words).type(.subheadline).foregroundStyle(Paint.text)
            if left.run.standing == .known(.canGoOn) { GoesOnThere() }
            if left.run.isActive { PhoneStopWork(store: store, run: left.run) }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}
