import ForgeStore
import ForgeWire
import ImageIO
import SwiftUI

/// A whole, validated result image, never a partially received picture.
struct PhoneResultImage: View {
    let store: FactoryStore
    let result: PhonePictureSubject
    let side: PictureSide
    var retries = true

    init(store: FactoryStore, result: ResultInfo, side: PictureSide, retries: Bool = true) {
        self.init(store: store, subject: PhonePictureSubject(result), side: side)
        self.retries = retries
    }

    init(store: FactoryStore, subject: PhonePictureSubject, side: PictureSide) {
        self.store = store
        self.result = subject
        self.side = side
    }

    @State private var image: CGImage?

    private struct Wanted: Hashable {
        let factory: String
        let result: PhonePictureSubject
        let connected: Bool
    }

    private var data: Loaded<PictureData>? {
        guard result.has(side) else { return nil }
        return store.shelf[picture: ResultPictureParams(factory: store.id, card: result.card, side: side)]
    }

    var body: some View {
        Group {
            if let image {
                Image(decorative: image, scale: 1).resizable().scaledToFit()
                    .clipShape(.rect(cornerRadius: Corner.box))
                    .overlay { RoundedRectangle(cornerRadius: Corner.box).strokeBorder(Paint.edge, lineWidth: Space.hair) }
                    .clipShape(.rect(cornerRadius: Corner.box))
            } else if let problem = data?.problem {
                if retries {
                    FailureLine(words: problem) { store.retry([.picture(ofCard: result.card, side)]) }
                } else {
                    EmptyLine("\(problem)")
                }
            } else if data?.value != nil {
                EmptyLine("The picture can't be shown.")
            } else if !store.isConnected {
                EmptyLine("Connect to your Mac to see this picture.")
            } else {
                RoundedRectangle(cornerRadius: Corner.box).fill(Paint.raised)
                    .accessibilityLabel(Text("The picture is on its way"))
            }
        }
        .task(id: Wanted(factory: store.id, result: result, connected: store.isConnected)) {
            if result.has(side) { store.want(.picture(ofCard: result.card, side)) }
        }
        .onChange(of: data?.value, initial: true) { _, data in image = data.flatMap(Self.decode) }
    }

    private static func decode(_ picture: PictureData) -> CGImage? {
        guard let source = CGImageSourceCreateWithData(picture.data as CFData, nil) else { return nil }
        return CGImageSourceCreateImageAtIndex(source, 0, nil)
    }
}
