#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI
import UniformTypeIdentifiers

/// The window while forged isn't running on this Mac: a button that starts it.
struct DeskAsleep: View {
    let session: Session

    @State private var starting = Starting()
    @Environment(\.startsForge) private var startForge
    @Environment(\.isDogfoodWindow) private var isDogfood
    @Environment(\.chooseForge) private var chooseForge

    var body: some View {
        DeskAlone {
            AppMark()
            if isDogfood {
                AloneTitle("Dogfood isn’t connected")
                AloneWords("Run `\(Dogfood.startCommand)` in the Pixelbots repository, then try again.")
            } else {
                AloneTitle(starting.isOn ? "Starting Pixelbots" : "Pixelbots isn't running")
                AloneWords(
                    startForge == nil
                        ? "Run `pixelbots daemon start` in Terminal."
                        : "Your bots work in the background, also while this window is closed. "
                            + "Once started, Pixelbots starts by itself when you log in.")
            }
        } foot: {
            if let problem = starting.problem { FailureLine(words: flowing(problem)) }
            HStack(spacing: Space.s) {
                if let chooseForge {
                    Button("Another Mac", action: chooseForge.does).buttonStyle(AnswerStyle(isQuiet: true))
                }
                if isDogfood {
                    Button("Try again") { session.retry([]) }.buttonStyle(AnswerStyle())
                } else if let startForge {
                    DeskGo("Start Pixelbots", isOn: !starting.isOn) { starting.start(startForge, session) }
                }
            }
        }
    }
}

/// A forged that's being started, and why it didn't.
@MainActor @Observable
final class Starting {
    private(set) var isOn = false
    private(set) var problem: String?

    func start(_ forged: Handed<@Sendable () async -> String?>, _ session: Session) {
        isOn = true
        Task {
            problem = await forged.does()
            isOn = false
            session.retry([])
        }
    }
}

/// The window while there's no factory: which code the bots work on, where
/// the factory goes, and one button.
struct DeskFirst: View {
    let session: Session
    var adding = false
    @Environment(\.dismiss) private var dismiss

    @State private var factory = NewFactory()
    @State private var choosing: Folder?
    @Environment(\.chooseForge) private var chooseForge

    private enum Folder { case code, place }

    var body: some View {
        DeskAlone {
            AppMark()
            AloneTitle(adding ? "New factory" : "Make your factory")
            AloneWords("Choose your code folder, then a separate folder for this factory’s pixelbots, rules and notes.")
        } foot: {
            VStack(spacing: Space.xl) {
                SettingsRows {
                    row(
                        .folder, "Your code",
                        factory.code.map { NewFactory.written($0) } ?? "Optional. You can add it later.",
                        factory.code == nil ? "Choose…" : "Change…", .code)
                    row(.product, "The factory goes in", NewFactory.written(factory.place), "Change…", .place)
                }
                if let problem = factory.problem { FailureLine(words: flowing(problem)) }
                HStack(spacing: Space.s) {
                    if adding {
                        Button("Cancel") { dismiss() }
                            .buttonStyle(AnswerStyle(isQuiet: true))
                            .keyboardShortcut(.cancelAction)
                            .disabled(factory.isMaking)
                    } else if let chooseForge {
                        Button("Another Mac", action: chooseForge.does).buttonStyle(AnswerStyle(isQuiet: true))
                    }
                    DeskGo("Make it", isOn: !factory.isMaking) {
                        Task {
                            guard await factory.make(in: session), adding else { return }
                            if let id = factory.place.lastPathComponent.asId { session.choose(id) }
                            dismiss()
                        }
                    }
                }
            }
        }
        .interactiveDismissDisabled(factory.isMaking)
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
        _ symbol: Symbol, _ name: LocalizedStringKey, _ folder: String, _ change: LocalizedStringKey,
        _ which: Folder
    ) -> some View {
        SettingsRow(symbol: symbol, name: name, why: "\(inALine(folder))") {
            Button(change) { choosing = which }.buttonStyle(AnswerStyle(isQuiet: which == .place, hangs: which == .place))
        }
        .disabled(factory.isMaking)
    }

    private var isChoosing: Binding<Bool> {
        // It's closed before its folder is handed over, so what was asked
        // for stays until then.
        Binding(get: { choosing != nil }, set: { _ in })
    }
}
#endif
