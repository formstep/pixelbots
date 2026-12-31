#if os(macOS)
import SwiftUI

/// An invitation, not another prompt. The existing draft goes along.
struct DeskTalk: View {
    let label: LocalizedStringKey
    let words: String

    @Environment(\.deskConversation) private var conversation

    var body: some View {
        HStack {
            Spacer()
            Button(label, systemImage: "bubble.left") {
                conversation.does(DeskConversation(words: words))
            }
            .buttonStyle(AnswerStyle())
        }
    }
}
#endif
