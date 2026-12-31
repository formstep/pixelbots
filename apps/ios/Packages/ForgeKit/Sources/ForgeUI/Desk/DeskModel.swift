#if os(macOS)
import ForgeStore
import ForgeText
import SwiftUI

/// The model the bots think with, and the list to choose another from. A
/// click on one is all it takes.
struct DeskModel: View {
    let store: FactoryStore

    @State private var editor: ModelsStore?
    @State private var isOpen = false

    var body: some View {
        Button { isOpen = true } label: {
            HStack(spacing: Space.s) {
                if editor?.saving == true { ProgressView().controlSize(.small) }
                Text(verbatim: shown).type(.body).foregroundStyle(Paint.text)
                Image(systemName: "chevron.up.chevron.down")
                    .imageScale(.small)
                    .foregroundStyle(Paint.muted)
            }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .hovered(Desk.rowCorner)
        .disabled(editor?.current == nil || editor?.saving == true)
        .popover(isPresented: $isOpen, arrowEdge: .bottom) { list }
        .task {
            let editor = editor ?? store.editModels()
            self.editor = editor
            await editor.reload()
        }
        .onDisappear { editor?.close() }
        .accessibilityLabel(Text("Model, \(shown)"))
    }

    private var shown: String {
        guard let editor else { return "" }
        if let current = editor.current { return current.shown }
        return editor.failure != nil || editor.unsupported ? "Not known" : ""
    }

    @ViewBuilder
    private var list: some View {
        if let editor {
            VStack(alignment: .leading, spacing: Desk.divide) {
                choice(.defaults, in: editor)
                ForEach([ModelSetting.Provider.claude, .codex], id: \.self) { provider in
                    DeskGroupName(words: provider.name)
                    ForEach(editor.models(of: provider), id: \.self) { model in
                        choice(.selected(provider, model), in: editor)
                    }
                }
                if let failure = editor.failure {
                    FailureLine(words: flowing(failure)) { Task { await editor.reload() } }
                        .padding(.horizontal, Desk.rowIn)
                }
            }
            .padding(Space.s)
            .frame(width: Desk.models)
        }
    }

    private func choice(_ setting: ModelSetting, in editor: ModelsStore) -> some View {
        let isChosen = editor.current == setting
        return Button {
            Task {
                await editor.choose(setting)
                if !editor.saveFailed { isOpen = false }
            }
        } label: {
            HStack(spacing: Space.s) {
                VStack(alignment: .leading, spacing: 0) {
                    Text(verbatim: setting.shown).type(.body).foregroundStyle(Paint.text)
                    if let about = setting.about {
                        Text(about).type(.footnote).foregroundStyle(Paint.muted)
                    }
                }
                Spacer(minLength: 0)
                if isChosen { Image(systemName: "checkmark").foregroundStyle(Paint.text) }
            }
            .padding(.vertical, Desk.divide)
        }
        .buttonStyle(DeskRowStyle())
        .disabled(!editor.canEdit)
        .accessibilityAddTraits(isChosen ? .isSelected : [])
    }
}

extension ModelSetting {
    /// `Opus`, `gpt-6.1-sol`: a short name is a word, a long one is as it is.
    fileprivate var shown: String {
        guard let model else { return "Factory's own" }
        return provider == .claude && !model.contains("-") ? model.prefix(1).uppercased() + model.dropFirst() : model
    }

    fileprivate var about: LocalizedStringKey? {
        switch self {
        case .defaults: "What the factory's files say"
        case .selected(.claude, "opus"): "For hard work. Uses the most of your plan."
        case .selected(.claude, "sonnet"): "For everyday work"
        case .selected(.claude, "haiku"): "Quick, for small things"
        case .selected: nil
        }
    }
}
#endif
