import ForgeStore
import SwiftUI

/// Only the lead chat offers its prompt slot to the question queue.
struct QuestionContext {
    let store: FactoryStore
    let seen: Seen
}

extension EnvironmentValues {
    @Entry var questionContext: QuestionContext?
}
