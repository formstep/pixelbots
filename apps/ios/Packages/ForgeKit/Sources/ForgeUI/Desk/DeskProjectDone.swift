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
                Button { whereabouts.push(.card(result.card)) } label: {
                    VStack(alignment: .leading, spacing: Space.s) {
                        if result.has(.after) { DeskResultThumbnail(store: store, result: result) }
                        InlineCardTitle(title: flowing(result.words), number: result.card)
                            .type(.body).foregroundStyle(Paint.text)
                        ResultCaption(result: result, moment: moment, looks: store.looks)
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                    .contentShape(.rect)
                }
                .buttonStyle(.plain).hovered(taller: 0)
                .opensInlineCard()
            }
        }
    }
}
#endif
