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
            ScrollView(.horizontal) {
                HStack(alignment: .top, spacing: Space.s) {
                    ForEach(results.prefix(3), id: \.card) { result in
                        Opening(place: .card(result.card), spoken: "\(result.tainted ? PhoneResultWarning.words + " " : "")\(flowing(result.words)), \(seen.moment.day(result.atMs)). Opens the work") {
                            VStack(alignment: .leading, spacing: Space.s) {
                                if result.tainted { PhoneResultWarning() }
                                if result.has(.after) {
                                    PhoneResultImage(store: store, result: result, side: .after)
                                        .frame(width: Phone.resultWidth, height: Phone.resultHeight, alignment: .top)
                                        .clipShape(.rect(cornerRadius: Corner.box))
                                }
                                Text(verbatim: flowing(result.words)).type(.subheadlineSemibold).foregroundStyle(Paint.text)
                                Text(verbatim: seen.moment.day(result.atMs)).type(.footnote).foregroundStyle(Paint.muted)
                            }
                            .frame(width: Phone.resultWidth, alignment: .leading)
                            .padding(Space.m)
                            .frame(maxHeight: .infinity, alignment: .top)
                            .modifier(ResultGround())
                            .contentShape(.rect)
                        }
                    }
                }
                // As high as the highest of them, and no higher.
                .fixedSize(horizontal: false, vertical: true)
            }
            .scrollIndicators(.hidden)
        }
    }
}
