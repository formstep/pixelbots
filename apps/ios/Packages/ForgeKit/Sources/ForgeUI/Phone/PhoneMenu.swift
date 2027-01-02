import ForgeStore
import ForgeText
import SwiftUI

/// The phone's quiet top-right menu. Pausing appears only on a Mac that supports it.
struct PhoneMenu: View {
    let session: Session
    let pairAgain: PairAgain?
    let usage: () -> Void
    let settings: () -> Void

    @State private var showsRepositories = false
    @State private var open = false
    @State private var afterClosing: (() -> Void)?

    var body: some View {
        Button { open = true } label: {
            Label("More", systemImage: "ellipsis").labelStyle(.iconOnly)
        }
        .accessibilityLabel("More")
        .popover(isPresented: $open) {
            PhoneFactoryChoices(
                session: session, pairAgain: pairAgain.map { pairing in
                    PairAgain(mac: pairing.mac) { afterClosing = pairing.act }
                },
                usage: { afterClosing = usage }, settings: { afterClosing = settings },
                close: { open = false }, help: { afterClosing = { showsRepositories = true } })
                .presentationCompactAdaptation(.popover)
                .onDisappear {
                    // UIKit must finish dismissing the popover before the
                    // same presenter can open a sheet or alert.
                    let action = afterClosing
                    afterClosing = nil
                    action?()
                }
        }
        .alert("Add a repository", isPresented: $showsRepositories) {
            Button("OK", role: .cancel) {}
        } message: {
            Text("On your paired Mac, open the factory menu and choose New factory… Select your repository under Your code.\n\nTo start a project in this factory, go to Projects and tap New project.")
        }
    }
}

struct PhoneFactoryChoices: View {
    let session: Session
    let pairAgain: PairAgain?
    let usage: () -> Void
    let settings: () -> Void
    let close: () -> Void
    let help: () -> Void

    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        FactoryPanel(session: session, close: close) {
            Button("Routines", systemImage: "clock.arrow.circlepath") {
                close()
                whereabouts.push(.routines)
            }
            .disabled(session.shown == nil)
            Button("Usage & limits", systemImage: "chart.pie") { close(); usage() }
                .disabled(session.shown == nil)
            Button("Settings", systemImage: "gearshape") { close(); settings() }
        } more: {
            if session.factories.value != nil {
                Button("Add repository", systemImage: "folder.badge.plus") {
                    close()
                    help()
                }
            }
            if let again = FactoryMenu.offers(pairAgain, session.reach) {
                Button("Pair again", systemImage: "qrcode") { close(); again.act() }
            }
        }
    }
}
