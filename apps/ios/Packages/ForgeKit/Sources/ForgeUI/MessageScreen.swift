import ForgeStore
import ForgeText
import SwiftUI

/// One message whole, that's too long for its chat.
struct MessageScreen: View {
    let store: FactoryStore
    let talk: Talk
    let id: String

    var body: some View {
        ScrollView {
            if let message = store.chat(talk).messages.first(where: { $0.id == id }) {
                MarkdownView(text: message.text)
                    .equatable()
                    .padding(.horizontal, Space.margin)
                    .padding(.vertical, Space.s)
            }
        }
        .docked(nil)
        .background(Paint.canvas)
    }
}
