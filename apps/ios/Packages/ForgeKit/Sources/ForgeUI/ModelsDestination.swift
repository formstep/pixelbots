import ForgeStore
import SwiftUI

/// The draft belongs to the pushed page, not to Settings' row redraws.
struct ModelsDestination: View {
    let session: Session
    let store: FactoryStore
    let name: String
    @State private var editor: ModelsStore?

    var body: some View {
        Group {
            if let editor {
                ModelsScreen(session: session, name: name, editor: editor)
            } else {
                Rectangle().fill(Paint.panel)
            }
        }
        .task { if editor == nil { editor = store.editModels() } }
        .preference(key: ExpandedSheet.self, value: true)
    }
}
