import ForgeDemo
import ForgeStore
import ForgeUI
import SwiftUI

@main struct ModelsApp: App {
    @State private var session = Session(link: FixtureLink(), clock: .demo(), limits: DemoLink.limits)

    private var look: String { ProcessInfo.processInfo.environment["LOOK"] ?? "dark" }

    var body: some Scene {
        WindowGroup {
            RootView(session: session)
                .preferredColorScheme(look == "light" ? .light : .dark)
                .dynamicTypeSize(look == "ax5" ? .accessibility5 : look == "ax3" ? .accessibility3 : .large)
        }
    }
}
