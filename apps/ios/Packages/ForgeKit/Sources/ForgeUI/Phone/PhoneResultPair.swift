import ForgeStore
import ForgeWire
import SwiftUI

/// Before and After beside each other. The picture opens, not the work.
struct PhoneResultPair: View {
    let store: FactoryStore
    let result: PhonePictureSubject

    init(store: FactoryStore, result: ResultInfo) {
        self.store = store
        self.result = PhonePictureSubject(result)
    }

    init(store: FactoryStore, subject: PhonePictureSubject) {
        self.store = store
        self.result = subject
    }

    @State private var shown: PictureSide?
    @AccessibilityFocusState private var focused: PictureSide?

    var body: some View {
        HStack(alignment: .top, spacing: Space.s) {
            ForEach(PictureSide.allCases.filter(result.has), id: \.self) { side in
                VStack(alignment: .leading, spacing: Space.xs) {
                    Text(side == .before ? "Before" : "After").type(.footnote).foregroundStyle(Paint.muted)
                        .accessibilityHidden(true)
                    Button {
                        store.answerInteraction.isEnlarged = true
                        shown = side
                    } label: {
                        PhoneResultImage(store: store, subject: result, side: side)
                            .frame(maxWidth: .infinity)
                            .frame(height: Phone.resultHeight, alignment: .top)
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
