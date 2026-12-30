/// A bounded group's identity, distinct from the message inside it.
enum ChatAnchor: Hashable, Sendable {
    case history(String)
    case newest
}
