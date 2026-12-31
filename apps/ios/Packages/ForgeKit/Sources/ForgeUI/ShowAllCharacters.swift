import SwiftUI

/// "Show all 17,400 characters", under a text that's cut. It opens the page
/// with the whole of it.
struct ShowAllCharacters: View {
    let count: Int
    let open: () -> Void

    var body: some View {
        Button(action: open) {
            ShowAll(words: "Show all \(count.formatted(.number.locale(Forges.english))) characters")
        }
        .buttonStyle(.plain)
        .hovered()
    }
}
