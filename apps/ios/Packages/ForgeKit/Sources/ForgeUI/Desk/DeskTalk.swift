#if os(macOS)
import SwiftUI

/// An invitation, not another prompt. The existing draft goes along.
struct DeskTalk: View {
    let label: LocalizedStringKey
    let words: String
    var file: FileContext?

    @Environment(\.deskConversation) private var conversation

    var body: some View {
        HStack {
            Spacer()
            Button {
                conversation.does(DeskConversation(words: words, file: file))
            } label: {
                Label { Text(label) } icon: { Symbol.chat.drawn(Desk.icon) }
            }
            .buttonStyle(AnswerStyle())
        }
    }
}
#endif
