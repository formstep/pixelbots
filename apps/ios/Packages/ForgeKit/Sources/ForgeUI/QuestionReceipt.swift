/// A session acknowledgment stays where the answer was given, not under
/// every future reply. The backend's durable answer line supersedes it.
struct QuestionReceipt: Identifiable {
    let id: Int
    let words: String
    let after: String?
    var doneCard: Int?
}
