#if os(macOS)
import ForgeStore
import ForgeText
import SwiftUI

struct DeskFactory: View {
    let session: Session
    @Environment(\.deskDestination) private var destination
    @Environment(\.chooseForge) private var chooseForge

    var body: some View {
        if let shown = session.shownFactory {
            Menu {
                if let work = session.shownWork {
                    WorkMenuItem(work: work, symbol: work.isPaused ? "play.fill" : "pause.fill")
                }
                Button("Routines", systemImage: "clock.arrow.circlepath") { destination.does(.routines) }
                Button("Used today", systemImage: "chart.pie") { destination.does(.used) }
                if session.isHere {
                    Button("Knowledge", systemImage: "book") { destination.does(.knowledge) }
                }
                Button("Settings", systemImage: "gearshape") { destination.does(.settings) }
                    .keyboardShortcut(",")
                let others = (session.factories.value ?? []).filter { $0.id != shown.id }
                if !others.isEmpty {
                    Divider()
                    ForEach(others, id: \.id) { factory in
                        Button { session.choose(factory.id) } label: {
                            Label { Text(verbatim: inALine(factory.name)) } icon: { Image(systemName: "building.2") }
                        }
                    }
                }
                if let chooseForge {
                    Divider()
                    Button("Another factory…", systemImage: "plus", action: chooseForge.does)
                }
            } label: {
                HStack(spacing: Space.m) {
                    Text(verbatim: inALine(shown.name)).type(.headline).foregroundStyle(Paint.text).lineLimit(1)
                    Spacer(minLength: Space.s)
                    Symbol.menu.drawn(Desk.icon).foregroundStyle(Paint.muted)
                }
                .frame(height: Desk.tile)
            }
            .accessibilityLabel(Text(verbatim: inALine(shown.name)))
            .menuStyle(.button).menuIndicator(.hidden).buttonStyle(DeskRowStyle())
            .padding(.horizontal, Desk.rowSides).padding(.bottom, Space.s)
        }
    }
}
#endif
