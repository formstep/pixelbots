#if os(macOS)
import AppKit
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// What your bots get at with your keys: the services they use, and the
/// secrets their commands are given. A bot sets up which; only you give the
/// key, here on the Mac that keeps it.
struct DeskAccess: View {
    let session: Session
    let store: FactoryStore

    @State private var door: ServerDoor?
    @State private var changing: SecretInfo?
    @State private var leaving: ServerInfo?
    @State private var problem: String?

    var body: some View {
        let servers = store.shelf.servers.value ?? []
        let secrets = store.shelf.secrets.value ?? []
        let failed = store.shelf.servers.problem ?? store.shelf.secrets.problem
        // Bots set these up, so there's nothing to say until one has.
        if !servers.isEmpty || !secrets.isEmpty || failed != nil {
            VStack(alignment: .leading, spacing: 0) {
                SectionLabel(name: "Services and keys")
                if let why = problem ?? failed { FailureLine(words: flowing(why)) }
                SettingsRows {
                    ForEach(servers, id: \.id) { server in row(server) }
                    ForEach(secrets, id: \.name) { secret in row(secret) }
                }
            }
            .confirmationDialog(
                Text(verbatim: "Disconnect \(inALine(leaving?.id ?? "")) on this Mac?"),
                isPresented: Binding(get: { leaving != nil }, set: { if !$0 { leaving = nil } }),
                titleVisibility: .visible, presenting: leaving
            ) { server in
                Button("Disconnect", role: .destructive) {
                    Task { problem = await store.disconnect(server: server.id) }
                }
                Button("Cancel", role: .cancel) {}
            } message: { server in
                Text(verbatim: AccessWords.goes(server))
            }
            .sheet(item: $door, onDismiss: { store.retry([.servers]) }) { door in
                DeskConnect(door: door) { self.door = nil }.onDisappear { door.cancel() }
            }
            .sheet(item: $changing) { secret in
                DeskSecret(store: store, secret: secret) { changing = nil }
            }
        }
    }

    private func row(_ server: ServerInfo) -> some View {
        SettingsRow(
            symbol: "puzzlepiece.extension", name: "\(inALine(server.id))",
            why: "\(AccessWords.stands(server))"
        ) {
            switch server.connect {
            case .nothing: EmptyView()
            case .other: Text("Not in this version").type(.footnote).foregroundStyle(Paint.muted)
            case .signIn, .token, .values:
                if server.connected {
                    Button("Disconnect…") { leaving = server }
                        .buttonStyle(AnswerStyle(isQuiet: true, hangs: true))
                } else {
                    Button("Connect…") { door = store.door(to: server) }.buttonStyle(AnswerStyle())
                }
            }
        }
    }

    private func row(_ secret: SecretInfo) -> some View {
        SettingsRow(
            symbol: "key", name: "\(inALine(secret.name))",
            why: "\(AccessWords.given(secret, session.moment))"
        ) {
            Button(secret.set ? "Change…" : "Set…") { changing = secret }
                .buttonStyle(AnswerStyle(isQuiet: secret.set, hangs: secret.set))
        }
    }
}

extension SecretInfo: Identifiable {
    public var id: String { name }
}

enum AccessWords {
    /// `Connected · 12 tools`
    static func stands(_ server: ServerInfo) -> String {
        if let error = server.lastError { return "Failed last time: \(inALine(error))" }
        if !server.connected { return "Not connected, so no bot can use it yet." }
        let tools = server.tools.map { " · \($0) \($0 == 1 ? "tool" : "tools")" } ?? ""
        return (server.connect == .nothing ? "Needs no key" : "Connected") + tools
    }

    /// `qa's npm run e2e gets it · last yesterday 08:43`
    static func given(_ secret: SecretInfo, _ moment: Moment) -> String {
        let uses = secret.usedBy.map { use in
            "\(inALine(use.bot)) for \(use.commands.map(inALine).joined(separator: ", "))"
        }
        let who = uses.isEmpty ? "No command is given it." : "Given to \(uses.joined(separator: ", and "))"
        guard secret.set else { return "\(who) · not set on this Mac" }
        return who + (secret.lastUsedMs.map { " · last used \(moment.when($0))" } ?? "")
    }

    /// What disconnecting takes, and what it doesn't: Forge forgets only what
    /// it kept.
    static func goes(_ server: ServerInfo) -> String {
        let id = inALine(server.id)
        let (kept, there) =
            switch server.connect {
            case .signIn, .nothing, .other:
                ("Your sign-in goes", "What you allowed at \(id) itself stays allowed until you end it there.")
            case .token: ("Its token goes", "The token itself still works until you revoke it at \(id).")
            case .values(let names):
                ("Its \(names.map(inALine).joined(separator: " and ")) goes",
                    "It still works until you change it at \(id).")
            }
        return "\(kept) from this Mac, and no bot can use \(id) until you connect it again. \(there)"
    }

    /// What a field is for, by the name forged takes it by.
    static func field(_ name: String) -> String { name == "token" ? "Its token" : inALine(name) }
}

/// Connects a service: what it needs, or its own page to sign in on.
struct DeskConnect: View {
    let door: ServerDoor
    let close: () -> Void

    @State private var values: [String: String] = [:]
    @Environment(\.openURL) private var open

    var body: some View {
        let id = inALine(door.server.id)
        DeskAsking {
            switch door.stage {
            case .needs(let names, let why):
                AloneTitle("Connect \(id)")
                AloneWords("It's kept on this Mac, and no bot sees it.")
                if let why { FailureLine(words: flowing(why)) }
                ForEach(names, id: \.self) { name in
                    SecretField(text: value(name), name: AccessWords.field(name))
                }
            case .starting:
                AloneTitle("Starting \(id)")
                ProgressView().controlSize(.small).accessibilityHidden(true)
            case .signIn(let page):
                AloneTitle("Sign in to \(id)")
                AloneWords("Forge waits here while you sign in at \(inALine(page.host() ?? "")).")
            case .connected:
                AloneSymbol(.done)
                AloneTitle("\(id) is connected")
                AloneWords("Your bots are offered its tools once you've said yes to them.")
            case .failed(let why):
                AloneTitle("That didn't work")
                FailureLine(words: flowing(why))
            }
        } buttons: {
            switch door.stage {
            case .needs(let names, _):
                DeskLeave("Cancel", act: close)
                DeskGo("Connect", isOn: names.allSatisfy { !values[$0, default: ""].isBlank }) {
                    door.connect(values.filter { names.contains($0.key) })
                    values = [:]
                }
            case .starting: DeskLeave("Cancel", act: close)
            case .signIn(let page):
                DeskLeave("Cancel", act: close)
                DeskGo("Open the page") { open(page) }
            case .connected: DeskGo("Done", act: close)
            case .failed:
                DeskLeave("Close", act: close)
                DeskGo("Try again") { door.connect() }
            }
        }
        .animation(Motion.fade, value: door.stage)
        .task { door.begin() }
    }

    private func value(_ name: String) -> Binding<String> {
        Binding(get: { values[name, default: ""] }, set: { values[name] = $0 })
    }
}

/// Sets, changes or deletes this Mac's value for a secret. It's never shown.
struct DeskSecret: View {
    let store: FactoryStore
    let secret: SecretInfo
    let close: () -> Void

    @State private var value = ""
    @State private var problem: String?
    @State private var isBusy = false
    @State private var isDeleting = false

    var body: some View {
        DeskAsking {
            AloneTitle("\(inALine(secret.name))")
            AloneWords(
                secret.set
                    ? "This Mac has a value for it. A new one takes its place."
                    : "It's kept on this Mac. Bots' commands are given it, and neither bots nor Forge ever show it.")
            if let problem { FailureLine(words: flowing(problem)) }
            SecretField(text: $value, name: secret.set ? "The new value" : "Its value")
        } buttons: {
            if secret.set {
                Button("Delete…") { isDeleting = true }.buttonStyle(AnswerStyle(isQuiet: true))
            }
            DeskLeave("Cancel", act: close)
            DeskGo("Keep it", isOn: !value.isBlank && !isBusy) {
                let new = value
                value = ""
                then { await store.set(secret: secret.name, to: new) }
            }
        }
        .confirmationDialog(
            Text(verbatim: "Delete this Mac's value for \(inALine(secret.name))?"),
            isPresented: $isDeleting, titleVisibility: .visible
        ) {
            Button("Delete", role: .destructive) { then { await store.delete(secret: secret.name) } }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("Forge can't show it first or bring it back. Commands that are given it don't run until you set it again.")
        }
    }

    private func then(_ change: @escaping () async -> String?) {
        isBusy = true
        Task {
            problem = await change()
            isBusy = false
            if problem == nil { close() }
        }
    }
}
#endif
