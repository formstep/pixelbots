#if os(macOS)
import SwiftUI

struct DeskSettingsLink: View {
    let name: LocalizedStringKey
    let symbol: Symbol
    let place: DeskPlace

    @Environment(\.deskDestination) private var destination

    var body: some View {
        Button { destination.does(place) } label: {
            HStack(spacing: Space.m) {
                DeskTile { symbol.drawn(Desk.icon) }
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
