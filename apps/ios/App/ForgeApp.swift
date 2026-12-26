import ForgeDemo
import ForgeStore
import ForgeUI
import SwiftUI

/// The entry, and nothing else: it makes the way to a Mac and hands it to
/// the screens. Until the relay's comes (milestone I6 of docs/spec-ios.md)
/// that's always the made-up factory; from then on only with `-demo`.
@main
struct ForgeApp: App {
    @State private var session = Session(
        link: DemoLink(), clock: .demo(), hues: DemoLink.hues, limits: DemoLink.limits)

    var body: some Scene {
        WindowGroup {
            RootView(session: session)
        }
    }
}
