#if os(macOS)
import ForgeText
import Foundation

struct DeskProjectWords {
    static func firstSentence(_ text: String) -> String {
        var first: String?
        text.enumerateSubstrings(in: text.startIndex..<text.endIndex, options: .bySentences) { words, _, _, stop in
            first = words
            stop = true
        }
        return flowing(first ?? text)
    }
}
#endif
