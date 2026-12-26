import ForgeWire

/// How the newest thing said in a chat begins, on the row that opens it:
/// `Travis: I put it on #61.` `messages` stand as forged gives them, the
/// oldest first. What Forge itself wrote is said only where nobody else
/// wrote, and a notice of an ask never: the ask is (docs/spec-ios.md §5.7).
public func newest(of messages: [MessageInfo], _ leader: Leader) -> String? {
    let said = messages.reversed().lazy.compactMap { message -> String? in
        switch message.authorKind {
        case .known(.you): start(of: message.text).map { "You: \($0)" }
        case .known(.bot):
            start(of: message.text).map { "\(leader.shown(message.author)): \($0)" }
        case .known(.forge), .known(.shell), .other: nil
        }
    }
    let forges = messages.reversed().lazy
        .filter { $0.authorKind == .known(.forge) && $0.approval?.asks == nil }
        .compactMap { start(of: $0.text) }
    return said.first ?? forges.first
}
