#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI
import UniformTypeIdentifiers

/// The window while forged isn't running on this Mac: a button that starts it.
struct DeskAsleep: View {
    let session: Session

    @State private var isStarting = false
    @State private var problem: String?
    @Environment(\.startForge) private var startForge
    @Environment(\.chooseForge) private var chooseForge

    var body: some View {
        DeskAlone {
            AppMark()
            AloneTitle(isStarting ? "Starting Forge" : "Forge isn't running")
            AloneWords(
                startForge == nil
                    ? "Run `forge` in a terminal to start it."
                    : "Your bots work in the background, also while this window is closed. "
                        + "Once started, Forge starts by itself when you log in.")
        } foot: {
            if let problem { FailureLine(words: flowing(problem)) }
            HStack(spacing: Space.s) {
                if let chooseForge {
                    Button("Another Forge", action: chooseForge).buttonStyle(AnswerStyle(isQuiet: true))
                }
                if let startForge {
                    DeskGo("Start Forge", isOn: !isStarting) {
                        isStarting = true
                        Task {
                            problem = await startForge()
                            isStarting = false
                            session.retry([])
                        }
                    }
                }
            }
        }
    }
}

/// The window while there's no factory: which code the bots work on, where
/// the factory goes, and one button.
struct DeskFirst: View {
    let session: Session

    @State private var factory = NewFactory()
    @State private var choosing: Folder?
    @Environment(\.chooseForge) private var chooseForge

    private enum Folder { case code, place }

    var body: some View {
        DeskAlone {
            AppMark()
            AloneTitle("Make your factory")
            AloneWords("It's a folder with your bots in it: what they're told, what they may do and what they've learned.")
        } foot: {
            VStack(spacing: Space.xl) {
                SettingsRows {
                    row(
                        "folder", "Your code",
                        factory.code.map { NewFactory.written($0) } ?? "None yet. You can add it later.",
                        factory.code == nil ? "Choose…" : "Change…", .code)
                    row("shippingbox", "The factory goes in", NewFactory.written(factory.place), "Change…", .place)
                }
                if let problem = factory.problem { FailureLine(words: flowing(problem)) }
                HStack(spacing: Space.s) {
                    if let chooseForge {
                        Button("Another Forge", action: chooseForge).buttonStyle(AnswerStyle(isQuiet: true))
                    }
                    DeskGo("Make it", isOn: !factory.isMaking) {
                        Task { await factory.make(in: session) }
                    }
                }
            }
        }
        .fileImporter(isPresented: isChoosing, allowedContentTypes: [.folder]) { result in
            // One importer does both: the last asked for says whose it is.
            guard case .success(let folder) = result, let choosing else { return }
            switch choosing {
            case .code: factory.code = folder
            case .place: factory.place = folder
            }
            self.choosing = nil
        }
    }

    private func row(
        _ symbol: String, _ name: LocalizedStringKey, _ folder: String, _ change: LocalizedStringKey,
        _ which: Folder
    ) -> some View {
        SettingsRow(symbol: symbol, name: name, why: "\(inALine(folder))") {
            Button(change) { choosing = which }.buttonStyle(AnswerStyle(isQuiet: which == .place))
        }
        .disabled(factory.isMaking)
    }

    private var isChoosing: Binding<Bool> {
        // It's closed before its folder is handed over, so what was asked
        // for stays until then.
        Binding(get: { choosing != nil }, set: { _ in })
    }
}

/// The first bots beside the lead, one question at a time.
struct DeskFirstBots: View {
    @Bindable var first: FirstBots
    let close: () -> Void

    @State private var narrows: FirstBots.Pick?

    var body: some View {
        DeskAsking {
            switch first.stage {
            case .opening, .suggesting, .adding:
                AloneTitle(first.stage == .adding ? "Adding them" : "One moment")
                ProgressView().controlSize(.small).accessibilityHidden(true)
            case .asks(let folder):
                AloneTitle("May Forge look at your project?")
                AloneWords("It sees what's in \(inALine(folder)) and suggests bots that fit. It changes nothing, and no bot reads along.")
            case .reading:
                AloneTitle("Looking at your project")
                ProgressView().controlSize(.small).accessibilityHidden(true)
            case .helps(let found, let unread):
                AloneTitle("What should your bots help with?")
                if let found { AloneWords("Forge found \(flowing(found)).") }
                if let unread { AloneWords(flowing(unread)) }
                DeskField(text: $first.answer, hint: "Build new features, find bugs…")
            case .picks:
                AloneTitle("Who should join?")
                if let problem = first.problem { FailureLine(words: flowing(problem)) }
                ScrollView {
                    Ruled {
                        ForEach($first.picks) { pick in
                            PickRow(pick: pick) { narrows = pick.wrappedValue }
                        }
                    }
                }
                .roomForGrounds()
                .frame(maxHeight: Desk.picks)
                .fixedSize(horizontal: false, vertical: true)
                .multilineTextAlignment(.leading)
            case .added(let bots):
                AloneSymbol(.done)
                AloneTitle(bots.count == 1 ? "It's here" : "They're here")
                AloneWords("Say what you want built. The lead takes it from there.")
            case .failed(let why):
                AloneTitle("That didn't work")
                FailureLine(words: flowing(why))
            }
        } buttons: {
            switch first.stage {
            case .opening, .reading, .suggesting, .adding: DeskLeave("Close", act: close)
            case .asks:
                Button("Go on without") { first.mayRead(false) }.buttonStyle(AnswerStyle())
                Button("Yes, look") { first.mayRead(true) }.buttonStyle(AnswerStyle(isFirst: true))
            case .helps:
                DeskLeave("Not now", act: close)
                DeskGo("Suggest bots") { first.suggestBots() }
            case .picks:
                let count = first.picks.filter(\.isTicked).count
                DeskLeave("Not now", act: close)
                DeskGo(count == 1 ? "Add 1 bot" : "Add \(count) bots", isOn: count > 0) { first.add() }
            case .added: DeskGo("Done", act: close)
            case .failed: DeskLeave("Close", act: close)
            }
        }
        .animation(Motion.fade, value: first.stage)
        .task { first.begin() }
        .sheet(item: $narrows) { pick in
            DeskRules(bot: pick.bot.name, rules: pick.rules) { await first.narrow(pick.id, to: $0) }
        }
    }
}

/// A bot that could join: its job, and what it may do.
private struct PickRow: View {
    @Binding var pick: FirstBots.Pick
    let narrow: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: Space.s) {
            Toggle(isOn: $pick.isTicked) {
                VStack(alignment: .leading, spacing: Space.xs) {
                    Text(verbatim: inALine(pick.bot.name)).type(.headline).foregroundStyle(Paint.text)
                    Text(verbatim: inALine(pick.bot.job)).type(.subheadline).foregroundStyle(Paint.text)
                    Text(verbatim: inALine(pick.bot.permissions)).type(.footnote).foregroundStyle(Paint.muted)
                    if let why = pick.bot.why {
                        Text(verbatim: inALine(why)).type(.footnote).foregroundStyle(Paint.muted)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .toggleStyle(DeskSwitchStyle())
            Button("Let it do less…", action: narrow)
                .buttonStyle(.plain)
                .type(.footnote)
                .foregroundStyle(pick.narrowed == nil ? Paint.muted : .text)
                .hovered()
                .accessibilityLabel(Text(verbatim: "Let \(inALine(pick.bot.name)) do less"))
        }
        .padding(.vertical, Space.m)
    }
}
#endif
