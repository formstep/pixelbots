#if os(macOS)
import AppKit
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// The three newest accepted results. A thumbnail opens the work page,
/// unlike a comparison on that page, which opens the picture large.
struct DeskProjectDone: View {
    let store: FactoryStore
    let results: [ResultInfo]
    let moment: Moment
    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: Space.xl, alignment: .top), count: Desk.few), spacing: Space.xl) {
            ForEach(results.prefix(Desk.few), id: \.card) { result in
                VStack(alignment: .leading, spacing: Space.xs) {
                    Button { whereabouts.push(.card(result.card)) } label: {
                        VStack(alignment: .leading, spacing: Space.xs) {
                            if result.tainted {
                                Text("from outside").type(.footnote).foregroundStyle(Paint.muted)
                            }
                            if result.has(.after) { DeskResultThumbnail(store: store, result: result) }
                            Text(verbatim: flowing(result.words)).type(.body).foregroundStyle(Paint.text)
                                .multilineTextAlignment(.leading)
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .contentShape(.rect)
                    }
                    .buttonStyle(.plain).hovered(taller: 0)
                    .accessibilityLabel(Text(verbatim: "\(result.tainted ? "from outside, " : "")\(flowing(result.words))"))
                    ResultCaption(result: result, moment: moment).type(.footnote)
                }
            }
        }
    }
}
#endif
