import ForgeText
import ForgeWire

/// The displayed row for an exact message, not an adjacent message. A
/// completed card run may fold that message under its last reply.
struct ReplyLanding {
    let row: String
    let opensFold: Bool

    init(message: MessageInfo, lines: [ChatLine]) {
        for case .bots(let last, let earlier) in lines where earlier.contains(where: { $0.id == message.id }) {
            row = last.replyId
            opensFold = true
            return
        }
        row = message.authorKind == .known(.bot) ? message.replyId : message.id
        opensFold = false
    }
}
