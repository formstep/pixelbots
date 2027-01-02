import ForgeDemo
import ForgeLink
import ForgePhone
import ForgeStore
import ForgeText
import ForgeUI
import SwiftUI

/// The entry, and nothing else: it makes the ways to a Forge and hands them
/// to the window, which asks for one and connects to nothing before.
///
/// For a script: `-demo` is the made-up factory, `-socket <path>` a forged on
/// this Mac, and `-open <place>` what shows first.
@main
struct ForgeMacApp: App {
    private let forges: DeskForges
    @State private var session = Self.session()

    init() {
        let keeper = PhoneKeeper(
            client: Self.client, name: Host.current().localizedName ?? "Mac")
        forges = DeskForges(
            here: { Self.session(at: Self.socket) },
            demo: { Session(link: DemoLink(hasPast: true), clock: .demo()) },
            away: Entry(keeper, clock: .phone))
        #if DEBUG
            guard let file = Self.said(after: "-picture") else { return }
            NSApplication.shared.setActivationPolicy(.prohibited)
            let page = page
            Task { await Picture.take(of: page, into: file, after: 3) }
        #endif
    }

    var body: some Scene {
        WindowGroup { page.environment(\.startForge, Engine.start) }
            .defaultSize(width: 1_180, height: 780)
            .windowStyle(.hiddenTitleBar)
            #if DEBUG
            .defaultLaunchBehavior(Self.said(after: "-picture") == nil ? .automatic : .suppressed)
            .restorationBehavior(Self.said(after: "-picture") == nil ? .automatic : .disabled)
            #endif
    }

    @ViewBuilder private var page: some View {
        let opening = Self.said(after: "-open")
        if let session {
            DeskView(session: session, opening: opening)
        } else {
            DeskStart(forges, opening: opening)
        }
    }

    private static let isDemo = CommandLine.arguments.contains("-demo")

    private static func said(after name: String) -> String? {
        let said = CommandLine.arguments
        guard let at = said.firstIndex(of: name), said.indices.contains(at + 1) else { return nil }
        return said[at + 1]
    }

    /// The one a script asked for.
    private static func session() -> Session? {
        if isDemo { return Session(link: DemoLink(hasPast: true), clock: .demo()) }
        return said(after: "-socket").map(session(at:))
    }

    private static func session(at socket: String) -> Session {
        let link = LocalLink(
            socket: socket, client: client, mac: Host.current().localizedName ?? "this Mac")
        return Session(link: link, clock: .phone)
    }

    private static var client: String {
        let version = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String
        return "forge-mac/\(version ?? "0")"
    }

    /// Where forged listens, as `forge` finds it.
    private static var socket: String {
        let home =
            ProcessInfo.processInfo.environment["FORGE_HOME"].map { URL(filePath: $0) }
            ?? .applicationSupportDirectory.appending(path: "forge")
        return home.appending(path: "forged.sock").path
    }
}
