import SwiftUI

@testable import ForgeStore
@testable import ForgeUI

/// The factory's chat as the app has it: pushed, on a tab, under the system's
/// bar and over the dock.
@main struct OlderApp: App {
    private static let given = ProcessInfo.processInfo.environment
    @State private var session = Session(
        link: OlderLink(
            isMixed: given["MIXED"] == "1",
            wait: .milliseconds(Int(given["WAIT"] ?? "") ?? 300)),
        clock: .demo())
    @State private var whereabouts = Whereabouts()
    @State private var path: [Place] = []
    @State private var watch = Watch()

    var body: some Scene {
        WindowGroup {
            TabView(selection: .constant(Tabs.bots)) {
                Tab(value: Tabs.bots) {
                    NavigationStack(path: $path) {
                        FirstScreen(session: session, tab: .bots)
                            .toolbarTitleDisplayMode(.inline)
                            .hidesSystemTabs()
                            .navigationDestination(for: Place.self) { place in
                                PushedScreen(session: session, place: place, tab: .bots)
                                    .toolbarTitleDisplayMode(.inline)
                                    .navigationTitle(Text(verbatim: "acme"))
                                    .hidesSystemTabs()
                            }
                    }
                }
            }
            .environment(whereabouts)
            .preferredColorScheme(.dark)
            .task {
                session.start()
                while session.shown?.bots.value == nil {
                    try? await Task.sleep(for: .milliseconds(20))
                }
                path = [.factorysChat]
                watch.start { session.shown?.chat(.lead).messages.count ?? 0 }
            }
            // What was seen, for the test to read.
            .overlay(alignment: .topTrailing) {
                VStack {
                    Text(verbatim: "seen")
                        .accessibilityIdentifier("seen")
                        .accessibilityLabel(Text(verbatim: watch.report))
                    Text(verbatim: "trace")
                        .accessibilityIdentifier("trace")
                        .accessibilityLabel(Text(verbatim: watch.trace.report))
                }
                .opacity(0.01)
                .allowsHitTesting(false)
            }
        }
    }
}
