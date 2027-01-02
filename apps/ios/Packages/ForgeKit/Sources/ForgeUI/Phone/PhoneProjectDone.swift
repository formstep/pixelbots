import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// The newest accepted results, scoped to this project. A Done tile opens
/// the work; it never intercepts a tap to open its picture instead.
struct PhoneProjectDone: View {
    let store: FactoryStore
    let project: String
    let seen: Seen
    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        let results = PhoneResultList.project(project, in: store)
        if !results.isEmpty {
            PhoneSection(name: "Done", all: store.shelf[results: project, before: nil].value.flatMap { $0.total > 3 ? $0.total : nil }) {
                whereabouts.push(.projectResults(project))
            }
            PhoneStrip {
                HStack(alignment: .top, spacing: Space.m) {
                    ForEach(results.prefix(3), id: \.card) { result in
                        Opening(place: .card(result.card), spoken: "\(flowing(result.words)), \(inALine(result.bot)), \(seen.moment.heading(result.atMs)). Opens the work") {
                            VStack(alignment: .leading, spacing: Space.s) {
                                if result.has(.after) {
                                    PhoneResultImage(store: store, result: result, side: .after, retries: false)
                                        .frame(maxWidth: .infinity)
                                        .frame(height: Phone.previewHeight, alignment: .top)
                                        .clipShape(.rect(cornerRadius: Corner.box))
                                }
                                InlineCardTitle(title: flowing(result.words), number: result.card)
                                    .type(.subheadlineSemibold).foregroundStyle(Paint.text)
                                Flowing {
                                    PhoneBotName(bot: result.bot, looks: seen.looks).foregroundStyle(Paint.muted)
                                        .metadataChip(onPanel: true)
                                    ResultCaption(result: result, moment: seen.moment).type(.subheadline)
                                        .metadataChip(onPanel: true)
                                }
                            }
                            .padding(Space.m)
                            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                            .modifier(ResultGround())
                            .contentShape(.rect)
                        }
                        .containerRelativeFrame(.horizontal) { width, _ in
                            Phone.resultWidth(in: width, single: results.count == 1)
                        }
                        .opensInlineCard()
                    }
                }
                // As high as the highest of them, and no higher.
                .fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}
