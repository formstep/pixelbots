import ForgeStore
import ForgeText
import SwiftUI

/// A factory-wide draft within Settings' navigation stack.
struct ModelsScreen: View {
    let session: Session
    let name: String
    let editor: ModelsStore

    @Environment(\.dismiss) private var dismiss
    @Environment(\.measures) private var measures
    @Environment(\.colorScheme) private var scheme
    @State private var late = false
    @State private var contentHeight: CGFloat = 0
    @State private var barHeight: CGFloat = 0

    private var gone: Bool {
        session.factories.value.map { !$0.contains { $0.id == editor.factory } } ?? false
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                if gone {
                    EmptyLine("\(name) isn't there any more.")
                    cancel
                } else {
                    if let reach = session.reach {
                        ReachLine(reach: reach, calendar: session.clock.calendar)
                    }
                    Text(verbatim: name)
                        .type(.title2)
                        .foregroundStyle(Paint.text)
                        .accessibilityAddTraits(.isHeader)
                        .padding(.top, Space.m)
                        .padding(.bottom, Space.s)
                    Text("Sets the factory’s default provider and model. Individual bot overrides are kept and apply only when their provider matches. Changes take effect on the next start or resume. Active sessions stay unchanged.")
                        .type(.subheadline)
                        .foregroundStyle(Paint.muted)
                    VStack(alignment: .leading, spacing: 0) {
                        controls
                    }
                    .padding(.top, Space.xxl)
                    if let draft = editor.draft, !editor.unsupported || editor.saveFailed {
                        textButton("Restore defaults") { editor.restoreDefaults() }
                            .disabled(!editor.canEdit || draft == .defaults)
                            .padding(.top, Space.xxl)
                        Text("Keeps individual bot overrides.")
                            .type(.subheadline)
                            .foregroundStyle(Paint.muted)
                            .padding(.top, Space.xs)
                        SectionLabel(name: "Command")
                        CommandView(command: draft.command)
                            .textSelection(.enabled)
                            .fixedSize(horizontal: false, vertical: true)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(Space.m)
                            .background(Paint.canvas, in: .rect(cornerRadius: Corner.box))
                    }
                    if editor.unsupported {
                        Text("Models can't be changed from this phone with this version of Pixelbots on your Mac. Update Pixelbots on your Mac, then try again.")
                            .type(.subheadline)
                            .foregroundStyle(Paint.muted)
                            .padding(.top, Space.xxl)
                        if !editor.saveFailed {
                            textButton("Try again") { Task { await editor.reload() } }
                                .disabled(!editor.connected || editor.loading)
                        }
                    }
                    if session.macConnected, let problem = session.factories.value?.first(where: { $0.id == editor.factory })?.problem {
                        FailureLine(words: flowing(problem))
                    } else if !session.macConnected {
                        Text("Connect to save.")
                            .type(.footnote)
                            .foregroundStyle(Paint.muted)
                            .padding(.top, Space.xxl)
                    }
                    if !editor.saveFailed { failure }
                    VStack(spacing: Space.s) {
                        Button { Task { await editor.save() } } label: {
                            Text("Save")
                                .type(.headline)
                                .foregroundStyle(Paint.text)
                                .padding(.vertical, Space.m)
                                .padding(.horizontal, Space.xl)
                                .frame(maxWidth: .infinity, minHeight: Space.control)
                                .background(Paint.raised, in: .capsule)
                        }
                        .buttonStyle(FaintWhenOff())
                        .lighterWhenOver()
                        .disabled(!editor.canSave)
                        cancel
                    }
                    .padding(.top, Space.xxl)
                    if editor.saveFailed { failure }
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, Space.margin)
            .padding(.bottom, Space.xl)
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { contentHeight = $0 }
        }
        .onGeometryChange(for: CGFloat.self) { $0.safeAreaInsets.top } action: { barHeight = $0 }
        .background(scheme == .dark ? Paint.canvas : .panel)
        .navigationTitle("Models")
        .toolbarTitleDisplayMode(.inline)
        .toolbar { ToolbarItem(placement: .principal) { BarTitleView(title: "Models") } }
        .preference(key: SheetPageHeight.self, value: contentHeight + barHeight)
        .late($late, while: editor.loading)
        .task { await editor.reload() }
        .onDisappear { editor.close() }
        .onChange(of: editor.confirmed) { _, confirmed in if confirmed { dismiss() } }
        .onChange(of: editor.failure) { _, failure in
            if let failure { AccessibilityNotification.Announcement(failure).post() }
        }
    }

    @ViewBuilder private var failure: some View {
        if let failure = editor.failure {
            if editor.saveFailed {
                FailureLine(words: flowing(failure))
                textButton("Reload setting") { Task { await editor.reload() } }
                    .disabled(!editor.connected || editor.loading || editor.saving)
            } else {
                FailureLine(words: flowing(failure)) { Task { await editor.reload() } }
                    .disabled(!editor.connected || editor.loading || editor.saving)
            }
        }
    }

    @ViewBuilder private var controls: some View {
        if editor.loading && late && editor.current == nil {
            SkeletonRows(hasLead: false, isShown: true)
        } else {
            if editor.canEdit {
                Menu {
                    Picker("Provider", selection: Binding(
                        get: { editor.draft?.provider },
                        set: { if let provider = $0 { editor.choose(provider) } }
                    )) {
                        ForEach(ModelSetting.Provider.allCases, id: \.self) { provider in
                            Text(verbatim: provider.name).tag(Optional(provider))
                        }
                    }
                } label: {
                    choiceRow("Provider", value: providerName, menu: true)
                        .accessibilityElement(children: .ignore)
                        .accessibilityLabel(Text(verbatim: "Provider, \(providerName), choose provider"))
                }
                .buttonStyle(.plain)
                .hovered()
                .accessibilityLabel(Text(verbatim: "Provider, \(providerName), choose provider"))
            } else {
                choiceRow("Provider", value: providerName)
            }
            if editor.canEdit, let provider = editor.draft?.provider {
                Menu {
                    Picker("Model", selection: Binding(
                        get: { editor.draft?.model ?? "" }, set: { editor.chooseModel($0) }
                    )) {
                        ForEach(models(provider), id: \.self) { model in
                            Text(verbatim: model).tag(model)
                        }
                    }
                } label: {
                    choiceRow("Model", value: modelName, mono: true, custom: custom, menu: true)
                        .accessibilityElement(children: .ignore)
                        .accessibilityLabel(Text(verbatim: "Model, \(modelName)\(custom ? ", custom model" : ""), choose model"))
                }
                .buttonStyle(.plain)
                .hovered()
                .accessibilityLabel(Text(verbatim: "Model, \(modelName)\(custom ? ", custom model" : ""), choose model"))
            } else {
                choiceRow("Model", value: modelName, mono: editor.draft?.model != nil, custom: custom)
            }
        }
    }

    private var providerName: String {
        if editor.unsupported && !editor.saveFailed { return "Unavailable" }
        return editor.draft?.provider?.name ?? (editor.draft == .defaults ? "Factory default" : editor.loading ? "Loading…" : "Unavailable")
    }
    private var modelName: String {
        if editor.unsupported && !editor.saveFailed { return "Unavailable" }
        return editor.draft?.model ?? (editor.draft == .defaults ? "Factory default" : editor.loading ? "Loading…" : "Unavailable")
    }
    private var custom: Bool {
        guard let draft = editor.draft, let provider = draft.provider, let model = draft.model else { return false }
        return !provider.models.contains(model)
    }
    private func models(_ provider: ModelSetting.Provider) -> [String] {
        var models = provider.models
        if editor.current?.provider == provider, let custom = editor.current?.model, !models.contains(custom) {
            models.append(custom)
        }
        return models
    }

    private func choiceRow(_ title: LocalizedStringKey, value: String, mono: Bool = false, custom: Bool = false, menu: Bool = false) -> some View {
        Row(hasLead: false) {} main: {
            HStack(spacing: Space.xs) {
                Text(title).type(.body)
                if menu {
                    Symbol.menu.drawn(beside: .body, measures).accessibilityHidden(true)
                }
            }
            .foregroundStyle(Paint.text)
            Text(verbatim: flowing(value))
                .font(mono ? measures.mono(.subheadline) : measures.font(.subheadline))
                .foregroundStyle(Paint.muted)
                .fixedSize(horizontal: false, vertical: true)
            if custom { Text("Custom model").type(.subheadline).foregroundStyle(Paint.muted) }
        } tail: {}
        .frame(minHeight: Space.tap)
    }

    private var cancel: some View {
        Button("Cancel") { dismiss() }
            .type(.body)
            .foregroundStyle(Paint.text)
            .frame(maxWidth: .infinity, minHeight: Space.control)
            .buttonStyle(.plain)
            .hovered()
    }

    private func textButton(_ title: LocalizedStringKey, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(title).type(.subheadlineSemibold)
                .frame(minHeight: Space.tap, alignment: .leading)
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .hovered()
        .foregroundStyle(Paint.text)
    }
}
