import ForgeStore
import ForgeText
import SwiftUI

/// The phone's quiet top-right menu. Pausing appears only on a Mac that supports it.
struct PhoneMenu: View {
    let session: Session
    let pairAgain: PairAgain?
    let usage: () -> Void
    let settings: () -> Void
    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        Menu {
            if let work = session.shownWork {
                WorkMenuItem(work: work, symbol: work.isPaused ? "play.fill" : "pause.fill")
            }
            Button("Routines", systemImage: "clock.arrow.circlepath") { whereabouts.push(.routines) }
                .disabled(session.shown == nil)
            Button("Usage & limits", systemImage: "chart.pie", action: usage)
                .disabled(session.shown == nil)
            Button("Settings", systemImage: "gearshape", action: settings)
            if (session.factories.value?.count ?? 0) > 1 {
                Section("Factories") {
                    ForEach(session.factories.value ?? [], id: \.id) { factory in
                        Button { session.choose(factory.id) } label: {
                            Text(verbatim: inALine(factory.name))
                            if let under = FactoryMenu.under(
                                factory, waiting: session.stores[factory.id]?.waiting ?? 0)
                            {
                                Text(verbatim: under)
                            }
                            if factory.id == session.shown?.id { Image(systemName: "checkmark") }
                        }
                    }
                }
            }
            if let again = FactoryMenu.offers(pairAgain, session.reach) {
                Section { Button("Pair again", systemImage: "qrcode", action: again.act) }
            }
        } label: {
            Image(systemName: "ellipsis")
                .font(.headline.weight(.semibold))
                .foregroundStyle(Paint.text)
                .frame(minHeight: Space.tap)
        }
        .accessibilityLabel("More")
    }
}
