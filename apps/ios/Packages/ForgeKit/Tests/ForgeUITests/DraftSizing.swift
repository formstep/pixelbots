import Observation
import SwiftUI

@testable import ForgeStore
@testable import ForgeUI

/// Changes one live screen's text size, without remaking it or its field.
@MainActor @Observable
final class DraftSizing {
    var size = DynamicTypeSize.large

    struct Screen: View {
        let session: Session
        let tab: Tabs
        let sizing: DraftSizing

        var body: some View {
            FirstScreen(session: session, tab: tab)
                .environment(\.dynamicTypeSize, sizing.size)
        }
    }
}
