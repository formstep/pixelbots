import ForgeStore
import ForgeWire
import SwiftUI

/// Before and After beside each other. The picture opens, not the work.
struct PhoneResultPair: View {
    let store: FactoryStore
    let result: ResultInfo

    @State private var shown: PictureSide?
    @AccessibilityFocusState private var focused: PictureSide?

    var body: some View {
        HStack(alignment: .top, spacing: Space.s) {
            ForEach(PictureSide.allCases.filter(result.has), id: \.self) { side in
                VStack(alignment: .leading, spacing: Space.s) {
                    Text(side == .before ? "Before" : "After").type(.footnote).foregroundStyle(Paint.muted)
                        .accessibilityHidden(true)
                    Button { shown = side } label: {
                        PhoneResultImage(store: store, result: result, side: side)
                            .frame(maxWidth: .infinity)
                            .frame(height: Phone.resultHeight)
                            .clipShape(.rect(cornerRadius: Corner.box))
                            .contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(Text(side == .before ? "Before, open picture" : "After, open picture"))
                    .accessibilityFocused($focused, equals: side)
                }
                .frame(maxWidth: .infinity)
            }
        }
        .modifier(PhonePicturePresentation(store: store, result: result, side: $shown) { focused = $0 })
    }
}
