import ForgeStore
import SwiftUI

/// Reading the providers belongs to this sheet. An unrelated full limit
/// should never look like a stop sign on every tab.
struct PhoneUsageSheet: View {
    let session: Session
    let store: FactoryStore
    let tab: Tabs

    var body: some View {
        NavigationStack {
            UsedScreen(session: session, store: store, tab: tab, isSheet: true)
                .environment(\.hasTabs, false)
                .navigationTitle("Usage & limits")
                .toolbarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) { CloseButton() }
                }
        }
    }
}
