#if os(macOS)
import SwiftUI

/// Every invitation to talk leads to the same chat. A question opens there,
/// rather than making a second answering surface on a work page.
struct DeskConversation: Hashable {
    var words = ""
    var question: Int?
    var file: FileContext?
}

extension EnvironmentValues {
    @Entry var deskConversation = Handed<@MainActor (DeskConversation) -> Void> { _ in }
}
#endif
