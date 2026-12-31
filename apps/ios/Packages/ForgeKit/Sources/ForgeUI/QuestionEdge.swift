import SwiftUI

/// A new content height can reveal more (for example a loaded result), even
/// if the person hasn't moved the scroll. Old read proof cannot cover it.
struct QuestionEdge: Equatable {
    let height: CGFloat
    let isAtEnd: Bool
}
