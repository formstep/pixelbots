import ForgeText
import ForgeStore
import ForgeWire
import SwiftUI

/// One result, apart from the others: its pictures on a ground of their own,
/// and under them what was done, by whom and when. A picture opens large, the
/// words open the work.
struct PhoneResultCard: View {
    let store: FactoryStore
    let result: ResultInfo
    let seen: Seen

    var body: some View {
        let words = flowing(result.words)
        VStack(alignment: .leading, spacing: 0) {
            if PictureSide.allCases.contains(where: result.has) {
                PhoneResultPair(store: store, result: result)
                    .padding(Space.s)
                    .padding([.horizontal, .top], Space.s)
                    .background {
                        // Tapping the gutter also opens the work. The two
                        // picture controls above it still open the viewer.
                        Opening(place: .card(result.card), spoken: words) {
                            RoundedRectangle(cornerRadius: Corner.bubble)
                                .fill(Paint.raised)
                                .padding([.horizontal, .top], Space.s)
                                .contentShape(.rect)
                        }
                        .accessibilityHidden(true)
                    }
            }
            Opening(place: .card(result.card), spoken: "\(words), \(inALine(result.bot)), \(seen.moment.heading(result.atMs)). Opens the work") {
                VStack(alignment: .leading, spacing: Space.s) {
                    InlineCardTitle(title: words, number: result.card)
                        .type(.headline).foregroundStyle(Paint.text)
                    Flowing {
                        Text(verbatim: inALine(result.bot)).type(.subheadline).foregroundStyle(Paint.muted)
                            .metadataChip(onPanel: true)
                        ResultCaption(result: result, moment: seen.moment).type(.subheadline)
                            .metadataChip(onPanel: true)
                    }
                }
                .padding(Space.l)
                .frame(maxWidth: .infinity, alignment: .leading)
                .contentShape(.rect)
            }
            .opensInlineCard()
        }
        .modifier(ResultGround())
    }
}

/// The ground that keeps one result apart from the next.
struct ResultGround: ViewModifier {
    func body(content: Content) -> some View {
        let shape = RoundedRectangle(cornerRadius: Corner.field, style: .continuous)
        content
            .background(Paint.panel, in: shape)
            .overlay { shape.strokeBorder(Paint.fieldEdge, lineWidth: Space.hair).allowsHitTesting(false) }
    }
}
