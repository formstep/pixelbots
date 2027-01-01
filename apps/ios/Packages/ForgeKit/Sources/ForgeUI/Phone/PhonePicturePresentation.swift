import ForgeStore
import ForgeWire
import SwiftUI

struct PhonePicturePresentation: ViewModifier {
    let store: FactoryStore
    let result: PhonePictureSubject
    @Binding var side: PictureSide?
    let closed: (PictureSide) -> Void

    @State private var last = PictureSide.after

    private struct Selection: Identifiable {
        let side: PictureSide
        var id: PictureSide { side }
    }

    func body(content: Content) -> some View {
        let selection = Binding(
            get: { side.map(Selection.init) }, set: { side = $0?.side })
        #if os(iOS)
            content.fullScreenCover(item: selection, onDismiss: {
                store.answerInteraction.isEnlarged = false
                closed(last)
            }) { chosen in
                viewer(chosen.side)
            }
            .onChange(of: side) { _, side in if let side { last = side } }
        #else
            content.sheet(item: selection, onDismiss: {
                store.answerInteraction.isEnlarged = false
                closed(last)
            }) { chosen in
                viewer(chosen.side)
            }
            .onChange(of: side) { _, side in if let side { last = side } }
        #endif
    }

    private func viewer(_ chosen: PictureSide) -> some View {
        PhonePictureViewer(store: store, subject: result, initial: chosen) { side = nil }
    }
}
