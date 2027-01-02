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
            // Before the pictures too: they're what you'd rely on.
            if result.tainted { PhoneResultWarning().padding([.horizontal, .top], Space.l) }
            if PictureSide.allCases.contains(where: result.has) {
                PhoneResultPair(store: store, result: result)
                    .padding(Space.l)
                    .background(Paint.raised, in: .rect(cornerRadius: Corner.bubble))
                    .padding([.horizontal, .top], Space.s)
            }
            VStack(alignment: .leading, spacing: Space.s) {
                Opening(place: .card(result.card), spoken: "\(words) Opens the work") {
                    Text(verbatim: words).type(.headline).foregroundStyle(Paint.text)
                        .multilineTextAlignment(.leading)
                        .frame(maxWidth: .infinity, minHeight: Space.tap, alignment: .bottomLeading)
                        .contentShape(.rect)
                }
                ResultCaption(result: result, moment: seen.moment, showingBot: true, alignment: .topLeading).type(.subheadline)
            }
            .padding(.horizontal, Space.l)
            .padding(.top, Space.l)
            .padding(.bottom, Space.xs)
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
            .overlay { shape.strokeBorder(Paint.fieldEdge, lineWidth: Space.hair) }
    }
}
