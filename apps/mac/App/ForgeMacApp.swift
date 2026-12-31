import ForgeDemo
import ForgeLink
import ForgeStore
import ForgeText
import ForgeUI
import SwiftUI

/// The entry, and nothing else: it makes the way to a Forge and hands it to
/// the window. `-demo` is the made-up factory; `-socket <path>` is a forged
/// on this Mac. Without either it says so and opens nothing: a default would
/// be the Forge you use every day.
@main
struct ForgeMacApp: App {
    @State private var session = Self.session()

    init() {
        #if DEBUG
            guard let file = Self.said(after: "-picture") else { return }
            guard let session else { return }
            let page = Self.page(session)
            Task { await Picture.take(of: page, into: file, after: 3) }
        #endif
    }

    var body: some Scene {
        WindowGroup {
            if let session {
                Self.page(session)
            } else {
                ContentUnavailableView(
                    "No Forge chosen", systemImage: "diamond",
                    description: Text("Start it with -demo, or with -socket and forged's socket."))
            }
        }
        .defaultSize(width: 1_180, height: 780)
        .windowStyle(.hiddenTitleBar)
    }

    private static func page(_ session: Session) -> DeskView {
        DeskView(
            session: session, results: isDemo ? Proof.demo : [], opening: said(after: "-open"))
    }

    private static var isDemo: Bool { CommandLine.arguments.contains("-demo") }

    private static func said(after name: String) -> String? {
        let said = CommandLine.arguments
        guard let at = said.firstIndex(of: name), said.indices.contains(at + 1) else { return nil }
        return said[at + 1]
    }

    private static func session() -> Session? {
        if isDemo { return Session(link: DemoLink(hasPast: true), clock: .demo()) }
        guard let socket = said(after: "-socket") else { return nil }
        let version = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String
        let link = LocalLink(
            socket: socket, client: "forge-mac/\(version ?? "0")",
            mac: Host.current().localizedName ?? "this Mac")
        return Session(link: link, clock: .phone)
    }
}
