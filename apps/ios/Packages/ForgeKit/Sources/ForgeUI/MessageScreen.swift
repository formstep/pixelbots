import ForgeStore
import ForgeText
import SwiftUI

/// One message whole, that's too long for its chat.
struct MessageScreen: View {
    let store: FactoryStore
    let talk: Talk
    let id: String

    @State private var readings = Readings()

    var body: some View {
        ScrollView {
            if let message = store.chat(talk).messages.first(where: { $0.id == id }) {
                let reading = readings.of(id, message.text)
                LazyVStack(alignment: .leading, spacing: 0) {
                    ForEach(reading.pieces, id: \.self) { parts in
                        MarkdownPiece(reading: reading, parts: parts).equatable()
                    }
                }
                .padding(.horizontal, Space.margin)
                .padding(.vertical, Space.s)
            }
        }
        .docked(nil)
        .background(Paint.canvas)
    }
}
