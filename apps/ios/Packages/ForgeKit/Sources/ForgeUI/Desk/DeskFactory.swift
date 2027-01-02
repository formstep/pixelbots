#if os(macOS)
import ForgeStore
import ForgeText
import SwiftUI

struct DeskFactory: View {
    let session: Session
    @Environment(\.deskDestination) private var destination
    @Environment(\.chooseForge) private var chooseForge

    @Environment(\.managesFactories) private var managesFactories
    @State private var adding = false
    @AppStorage("dogfoodCheckout") private var checkout = ""
    @State private var problem: String?

    var body: some View {
        if let shown = session.shownFactory {
            Menu {
                Group {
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
                    if managesFactories {
                        if others.isEmpty { Divider() }
                        Button("Dogfood", systemImage: "hammer") { Task { await dogfood() } }
                    }
                    if managesFactories || chooseForge != nil { Divider() }
                    if managesFactories {
                        Button("New factory…", systemImage: "plus") { adding = true }
                    }
                    if let chooseForge {
                        Button("Change connection…", systemImage: "arrow.triangle.2.circlepath", action: chooseForge.does)
                    }
                }
                .labelStyle(.titleAndIcon)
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
            .sheet(isPresented: $adding) { DeskFirst(session: session, adding: true) }
            .alert("Can’t open Dogfood", isPresented: Binding(
                get: { problem != nil }, set: { if !$0 { problem = nil } })
            ) {
                Button("OK", role: .cancel) {}
            } message: {
                Text(verbatim: problem ?? "")
            }
        }
    }

    /// Keep the regular window and its drafts. Only the installed app is launched,
    /// never code from the checkout selected in the panel.
    private func dogfood() async {
        var root = checkout
        if root.isEmpty || !Dogfood.isRunning(in: root) {
            let panel = NSOpenPanel()
            panel.canChooseFiles = false
            panel.canChooseDirectories = true
            panel.message = "Choose the Pixelbots repository where you run Dogfood."
            panel.prompt = "Open Dogfood"
            guard await panel.begin() == .OK, let folder = panel.url else { return }
            root = folder.resolvingSymlinksInPath().path
        }
        guard Dogfood.isRunning(in: root) else {
            problem = "Run “pixelbots dogfood” in the Pixelbots repository, then choose that folder here."
            return
        }
        do {
            _ = try await NSWorkspace.shared.openApplication(
                at: Bundle.main.bundleURL, configuration: Dogfood.configuration(in: root))
            checkout = root
        } catch {
            problem = error.localizedDescription
        }
    }
}

extension EnvironmentValues {
    @Entry var isDogfoodWindow = ProcessInfo.processInfo.environment["FORGE_DOGFOOD_WINDOW"] == "1"
}

enum Dogfood {
    private static func home(in root: String) -> URL {
        URL(filePath: root).appending(path: ".dogfood/home")
    }

    static func isRunning(in root: String) -> Bool {
        let socket = home(in: root).appending(path: "forged.sock")
        guard socket.resolvingSymlinksInPath().path == socket.path,
              let attributes = try? FileManager.default.attributesOfItem(atPath: socket.path) else { return false }
        return attributes[.type] as? FileAttributeType == .typeSocket
            && attributes[.ownerAccountID] as? UInt32 == getuid()
    }

    static func configuration(in root: String) -> NSWorkspace.OpenConfiguration {
        let config = NSWorkspace.OpenConfiguration()
        let home = home(in: root)
        config.createsNewApplicationInstance = true
        config.arguments = ["-socket", home.appending(path: "forged.sock").path]
        config.environment = ["FORGE_HOME": home.path, "FORGE_NO_LAUNCHD": "1", "FORGE_DOGFOOD_WINDOW": "1"]
        return config
    }
}
#endif
