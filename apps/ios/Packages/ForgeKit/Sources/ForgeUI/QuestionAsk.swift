import ForgeStore
import ForgeWire
import SwiftUI

/// One exact ask, in the prompt's place. All kinds use AskPage and the
/// existing answer implementations; this owns only scrolling/read proof.
struct QuestionAsk: View {
    let info: ApprovalInfo
    let store: FactoryStore
    let seen: Seen
    let room: CGFloat
    var wordsChanged: @MainActor (Bool) -> Void = { _ in }
    var answered: (String, Int?) -> Void = { _, _ in }
    @State private var hasChanged = false

    var body: some View {
        ReadQuestion(
            info: info, store: store, seen: seen, room: room, hasChanged: hasChanged,
            wordsChanged: wordsChanged, answered: answered)
            // Reading and answer drafts belong to this exact revision. A new
            // revision starts with no proof, even before its task is started.
            .id(info)
            .onChange(of: info) { old, new in
                hasChanged = true
                store.answers.look(at: [new], after: [old], in: store)
            }
    }
}
