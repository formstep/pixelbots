/// Structured resolution beside a chat notice (spec §6.6). Unknown endings
/// remain visible; notice words are never evidence of an answer.
public struct AskEnded: Decodable, Hashable, Sendable {
    public var kind: String
    public var command: Bool
    public var how: Ending

    public enum Ending: Decodable, Hashable, Sendable {
        case answered(answer: String, edited: Bool)
        case expired, superseded
        case unknown

        private enum Keys: String, CodingKey { case answered }
        private struct Answer: Decodable { let answer: String; let edited: Bool }

        public init(from decoder: any Decoder) throws {
            if let word = try? decoder.singleValueContainer().decode(String.self) {
                self = switch word {
                case "expired": .expired
                case "superseded": .superseded
                default: .unknown
                }
            } else if let box = try? decoder.container(keyedBy: Keys.self),
                let answer = try? box.decode(Answer.self, forKey: .answered)
            {
                self = .answered(answer: answer.answer, edited: answer.edited)
            } else {
                self = .unknown
            }
        }
    }
}
