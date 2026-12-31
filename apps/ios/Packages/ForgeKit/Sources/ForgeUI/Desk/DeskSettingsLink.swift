#if os(macOS)
import SwiftUI

struct DeskSettingsLink: View {
    let name: LocalizedStringKey
    let symbol: String
    let place: DeskPlace

    @Environment(\.deskDestination) private var destination

    var body: some View {
        Button { destination.does(place) } label: {
            HStack(spacing: Space.m) {
                DeskTile { Image(systemName: symbol) }
                Text(name).type(.body).foregroundStyle(Paint.text)
                Spacer(minLength: Space.m)
                Image(systemName: "chevron.right").foregroundStyle(Paint.muted)
            }
            .padding(.vertical, Space.s)
        }
        .buttonStyle(DeskRowStyle(hangs: true))
    }
}
#endif
