#if os(macOS)
import AppKit
import ForgeStore
import ForgeWire
import SwiftUI

struct DeskResultThumbnail: View {
    let store: FactoryStore
    let result: ResultInfo
    @State private var image: NSImage?

    private var data: Loaded<PictureData> {
        store.shelf[picture: ResultPictureParams(factory: store.id, card: result.card, side: .after)]
    }

    var body: some View {
        Group {
            if let image {
                Image(nsImage: image).resizable().scaledToFit()
                    .clipShape(.rect(cornerRadius: Corner.box))
                    .overlay {
                        RoundedRectangle(cornerRadius: Corner.box)
                            .strokeBorder(Paint.fieldEdge, lineWidth: Space.hair)
                            .allowsHitTesting(false)
                    }
            } else if data.problem != nil || data.value != nil {
                Text("The picture can't be shown.").type(.footnote).foregroundStyle(Paint.muted)
            } else {
                RoundedRectangle(cornerRadius: Corner.box).fill(Paint.raised)
                    .aspectRatio(Desk.picture, contentMode: .fit)
            }
        }
        .accessibilityHidden(true)
        .task(id: store.isConnected) { store.want(.picture(ofCard: result.card, .after)) }
        .onChange(of: data.value, initial: true) { _, value in image = value.flatMap { NSImage(data: $0.data) } }
    }
}
#endif
