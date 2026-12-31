#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// Bots, skills and routines from somebody else's repository: where it is,
/// then all it would write, then a yes that counts for just that.
struct DeskTemplate: View {
    @Bindable var installing: Installing
    let leave: () -> Void

    /// Whether what's shown was read to its end.
    @State private var isRead = false
    @State private var narrows: Template.Bot?

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            switch installing.stage {
            case .asks, .reading: asks
            case .shown(let template), .installing(let template): shown(template)
            case .installed(let installed): done(installed)
            }
        }
        .frame(width: Desk.sheet)
        .padding(Space.xxl)
        .background(Paint.panel)
        .animation(Motion.fade, value: installing.stage)
        .onChange(of: installing.stage) { before, now in
            // One that failed to install is still the one you read.
            if case .shown = now, case .installing = before { return }
            if case .installing = now { return }
            isRead = false
        }
        .sheet(item: $narrows) { bot in
            if case .shown(let template) = installing.stage {
                DeskRules(bot: bot.name, rules: template.rules(of: bot.id) ?? "") { rules in
                    await installing.narrow(bot.id, to: rules)
                }
            }
        }
    }

    // MARK: Where it is

    @ViewBuilder
    private var asks: some View {
        let isReading = installing.stage == .reading
        SheetHead(name: "Add a template") {
            Text("Bots, skills and routines that somebody shares in a Git repository. You see all of it before anything is added.")
        }
        VStack(spacing: Space.s) {
            DeskField(text: $installing.address, hint: "https://… or a folder on this Mac")
            DeskField(text: $installing.folder, hint: "Folder in it, if it isn't at the top")
            DeskField(text: $installing.version, hint: "Branch, tag or commit, if not the newest")
        }
        .disabled(isReading)
        if let problem = installing.problem { FailureLine(words: flowing(problem)) }
        SheetFoot {
            if isReading { ProgressView().controlSize(.small).accessibilityLabel("Reading it") }
            DeskLeave("Cancel", act: leave)
            DeskGo("Look at it", isOn: installing.canLook) { installing.look() }
        }
    }

    // MARK: All it would write

    @ViewBuilder
    private func shown(_ template: Template) -> some View {
        let isInstalling = installing.stage == .installing(template)
        SheetHead(name: "\(inALine(template.name)) \(inALine(template.version))") {
            Text(verbatim: Self.source(template)).textSelection(.enabled)
        }
        ScrollView {
            // Lazy: its files may be long.
            LazyVStack(alignment: .leading, spacing: 0) {
                TemplatePage(template: template) { narrows = $0 }
                Color.clear.frame(height: Space.xs)
                    .onScrollVisibilityChange { if $0 { read(template) } }
            }
        }
        // What's read again after a change begins at its top.
        .id(template)
        .frame(height: Desk.picks)
        .disabled(isInstalling)
        if let problem = installing.problem { FailureLine(words: flowing(problem)) }
        SheetFoot {
            if !isRead, template.refused.isEmpty {
                Text("Scroll to the end to add it.").type(.footnote).foregroundStyle(Paint.muted)
                Spacer(minLength: 0)
            }
            DeskLeave("Cancel", act: leave)
            Button("Another") { installing.back() }.buttonStyle(AnswerStyle()).disabled(isInstalling)
            DeskGo("Add it", isOn: isRead && !isInstalling && template.refused.isEmpty) { installing.install() }
        }
    }

    /// A moment after its end is seen: the Return that asked for a short one
    /// doesn't add it too.
    private func read(_ template: Template) {
        Task {
            try? await Task.sleep(for: Desk.rest)
            if installing.stage == .shown(template) { isRead = true }
        }
    }

    /// `by acme, from https://…, folder web, commit 4f2a91c…`
    static func source(_ template: Template) -> String {
        [
            template.author.isBlank ? nil : "by \(inALine(template.author))",
            "from \(inALine(template.url))",
            template.folder.isEmpty ? nil : "folder \(inALine(template.folder))",
            "commit \(inALine(template.commit))",
        ].compactMap(\.self).joined(separator: ", ")
    }

    // MARK: Added

    @ViewBuilder
    private func done(_ installed: InstalledTemplate) -> some View {
        SheetHead(name: "\(inALine(installed.name)) is added") {
            if installed.switchedOff.isEmpty {
                Text("Its bots are in the sidebar.")
            } else {
                Text("Its routines are off: \(installed.switchedOff.map(inALine).joined(separator: ", ")). Switch on the ones you want in Settings.")
            }
        }
        SheetFoot { DeskGo("Done", act: leave) }
    }
}

/// What installing a template would write. The words between Forge's own are
/// from outside: a bot's rules and a file stand on a ground of their own, so
/// that none passes for Forge's.
private struct TemplatePage: View {
    let template: Template
    let narrow: (Template.Bot) -> Void

    @State private var open: Set<String> = []

    var body: some View {
        if !template.refused.isEmpty {
            Label("It can't be added as it is", systemImage: "exclamationmark.triangle")
                .type(.headline).foregroundStyle(Paint.bad)
            lines(template.refused).padding(.bottom, Space.l)
        }
        if !template.description.isBlank {
            Text(verbatim: flowing(template.description)).type(.body).foregroundStyle(Paint.text)
        }
        ForEach(template.bots) { bot in
            VStack(alignment: .leading, spacing: Space.s) {
                HStack(alignment: .firstTextBaseline, spacing: Space.m) {
                    Text(verbatim: "\(inALine(bot.id)) (\(inALine(bot.name)))")
                        .type(.headline).foregroundStyle(Paint.text)
                    Spacer(minLength: 0)
                    Button("Let it do less…") { narrow(bot) }.buttonStyle(AnswerStyle())
                        .accessibilityLabel(Text(verbatim: "Let \(inALine(bot.name)) do less"))
                }
                if !bot.description.isBlank {
                    Text(verbatim: flowing(bot.description)).type(.callout).foregroundStyle(Paint.text)
                }
                note(bot.narrowedFrom == nil ? "What it may do" : "What it may do, as you changed it")
                TemplateText(text: bot.permissions)
                if let theirs = bot.narrowedFrom {
                    note("What the template lets it do")
                    TemplateText(text: theirs)
                }
                if !bot.grants.isEmpty {
                    Text("You allowed a bot of this name more on this Mac before. This one would have it too:")
                        .type(.callout).foregroundStyle(Paint.bad)
                    lines(bot.grants)
                }
                if let forgets = bot.forgets {
                    Text(verbatim: forgets).type(.callout).foregroundStyle(Paint.bad)
                }
            }
            .padding(.top, Space.xl)
        }
        VStack(alignment: .leading, spacing: Space.s) {
            named("Skills", template.skills)
            named("Routines", template.routines, after: "Each stays off until you switch it on.")
            ForEach(template.mcp, id: \.self) { service in
                named("Service", [service.server], after: service.inFactory ? nil : "This factory doesn't have it, so its bots can't use it yet.")
            }
        }
        .padding(.top, Space.xl)
        Text("Its files").type(.headline).foregroundStyle(Paint.text)
            .accessibilityAddTraits(.isHeader)
            .padding(.top, Space.xl)
        ForEach(template.files, id: \.path) { file in
            let isOpen = open.contains(file.path)
            Button { open.formSymmetricDifference([file.path]) } label: {
                HStack(spacing: Space.s) {
                    Image(systemName: isOpen ? "chevron.down" : "chevron.right").imageScale(.small)
                        .foregroundStyle(Paint.muted)
                        .accessibilityHidden(true)
                    Text(verbatim: inALine(file.path)).type(.callout).foregroundStyle(Paint.text)
                    Spacer(minLength: 0)
                }
                .padding(.vertical, Space.s)
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .hovered()
            .accessibilityValue(isOpen ? "open" : "closed")
            if isOpen { TemplateText(text: file.text) }
        }
    }

    private func note(_ words: LocalizedStringKey) -> some View {
        Text(words).type(.footnote).foregroundStyle(Paint.muted)
    }

    private func lines(_ all: [String]) -> some View {
        ForEach(Array(all.enumerated()), id: \.offset) { _, line in
            Text(verbatim: inALine(line)).type(.callout).foregroundStyle(Paint.text)
        }
    }

    @ViewBuilder
    private func named(_ what: String, _ names: [String], after: LocalizedStringKey? = nil) -> some View {
        if !names.isEmpty {
            HStack(alignment: .firstTextBaseline, spacing: Space.m) {
                Text(verbatim: what).foregroundStyle(Paint.muted).frame(width: Desk.clock * 2, alignment: .leading)
                VStack(alignment: .leading, spacing: Space.xs) {
                    Text(verbatim: names.map(inALine).joined(separator: ", ")).foregroundStyle(Paint.text)
                    if let after { note(after) }
                }
            }
            .type(.callout)
            .accessibilityElement(children: .combine)
        }
    }
}

private extension Template.Bot {
    var forgets: String? {
        guard let memories, memories > 0 else { return nil }
        let left = memories == 1 ? "1 memory, which goes" : "\(memories) memories, which go"
        return "An earlier bot of this name left \(left) when you add this one."
    }
}

/// Text of a template's, line by line, with a mark for what's hidden in it.
private struct TemplateText: View {
    let text: String

    @Environment(\.measures) private var measures

    var body: some View {
        LazyVStack(alignment: .leading, spacing: 0) {
            ForEach(Array(lines.enumerated()), id: \.offset) { _, line in
                Text(verbatim: line.isEmpty ? " " : unbroken(String(line)))
                    .font(measures.mono(.footnote))
                    .type(.footnote)
                    .foregroundStyle(Paint.text)
            }
        }
        .textSelection(.enabled)
        .padding(Space.m)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Paint.field, in: .rect(cornerRadius: Corner.box))
    }

    /// Without the empty one after the last line's end.
    private var lines: [Substring] {
        let all = marked(text, .many).split(separator: "\n", omittingEmptySubsequences: false)
        return all.count > 1 && all.last?.isEmpty == true ? all.dropLast() : all
    }
}

/// A bot's `bot.toml`, to let it do less before it's added. forged takes
/// nothing that lets it do more.
struct DeskRules: View {
    let bot: String
    @State var rules: String?
    /// Gives why they aren't taken.
    let use: (String) async -> String?

    @State private var problem: String?
    @State private var isSaving = false
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        DeskEditor(name: "Let \(inALine(bot)) do less", text: $rules, problem: problem, isSaving: isSaving) {
            Text("Change only what's under [permissions], and only to allow less.")
                .type(.subheadline).foregroundStyle(Paint.muted)
        } save: {
            guard let rules else { return }
            isSaving = true
            Task {
                problem = await use(rules)
                isSaving = false
                if problem == nil { dismiss() }
            }
        }
    }
}
#endif
