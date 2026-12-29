/// One request for older history. A deliberate search owns its feedback;
/// ordinary top paging may instead put a failure above the chat.
public enum OlderPage: Equatable, Sendable {
    case read(Int)
    case ended
    case busy
    case failed(String)
    case cancelled
}
