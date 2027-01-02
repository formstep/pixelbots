#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// What a bot is told, its skills, and what it may do, to read. Nothing here
/// changes it: that's done by asking a bot (ADR 38).
struct DeskBotAbout: View {
    let session: Session
    let store: FactoryStore
    let bot: String

    var body: some View {
        let read = store.shelf[about: bot]
        let known = store.bots.value?.first { $0.id == bot }
        Page(
            session, store, .chats, needs: [.bots, .about(bot)], writer: Writer(store, .bot(bot)),
            problems: [read.problem, store.bots.problem], isRead: read.value != nil, hasLead: false, hasPrompt: false
        ) { seen in
            if let known {
                BotHead(bot: known, look: seen.looks[bot], works: store.works(known))
                    .padding(.top, Space.l)
            }
        } content: { _ in
            if let its = read.value { sections(its) }
        }
    }

    @ViewBuilder
    private func sections(_ its: BotAbout) -> some View {
        SectionLabel(name: "What it\u{2019}s told", isFirst: true)
        if its.told.allSatisfy(\.isWhitespace) {
            EmptyLine("No custom instructions. Include any requirements in your message to this pixelbot.")
        } else {
            MarkdownView(text: its.told, style: .desk).equatable().textSelection(.enabled)
        }
        if !its.skills.isEmpty {
            SectionLabel(name: "Skills")
            ForEach(its.skills, id: \.id) { skill in
                DeskFold(skill.id, about: skill.description) { Skill(text: skill.text) }
            }
        }
        if !its.rules.isEmpty {
            SectionLabel(name: "What it may do")
            VStack(alignment: .leading, spacing: Space.l) {
                ForEach(RuleAbout.Mode.allCases, id: \.self) { mode in
                    Rules(mode: mode, rules: its.rules.filter { $0.mode == .known(mode) })
                }
            }
            if !its.policies.isEmpty {
                let policies = its.policies.map(flowing).joined(separator: " ")
                small("For the whole factory, and over all of these: \(policies)")
            }
        }
        if let model = its.model {
            SectionLabel(name: "Model")
            Text(verbatim: inALine(model)).type(.callout).foregroundStyle(Paint.text)
            small("From this pixelbot’s instructions. A model choice in Chat or Settings can override it.")
        }
    }

    private func small(_ words: String) -> some View {
        Text(verbatim: words).type(.footnote).foregroundStyle(Paint.muted)
            .textSelection(.enabled)
            .padding(.top, Space.m)
    }
}

/// What a skill says, under its name.
private struct Skill: View {
    let text: String?

    var body: some View {
        Group {
            if let text {
                MarkdownView(text: text, style: .desk).equatable().textSelection(.enabled)
            } else {
                Text("Its file can\u{2019}t be read.").type(.callout).foregroundStyle(Paint.muted)
            }
        }
        .padding(Space.l)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Paint.panel, in: .rect(cornerRadius: Corner.box))
        .padding(.vertical, Space.s)
    }
}

/// All a bot does by itself, all it asks about, or all it never does.
private struct Rules: View {
    let mode: RuleAbout.Mode
    let rules: [RuleAbout]

    @Environment(\.measures) private var measures

    var body: some View {
        if !rules.isEmpty {
            HStack(alignment: .firstTextBaseline, spacing: Space.m) {
                Text(name).foregroundStyle(Paint.muted).frame(width: Desk.clock * 2, alignment: .leading)
                VStack(alignment: .leading, spacing: Space.xs) {
                    if !words.isEmpty { Text(verbatim: words).foregroundStyle(Paint.text) }
                    ForEach(Array(alone.enumerated()), id: \.offset) { _, rule in
                        HStack(alignment: .firstTextBaseline, spacing: Space.s) {
                            Text(verbatim: unbroken(inALine(rule.what)))
                                .font(rule.isCommand ? measures.mono(.footnote) : nil)
                                .foregroundStyle(Paint.text)
                            if rule.byYou {
                                Text("you said so").type(.footnote).foregroundStyle(Paint.muted)
                            }
                        }
                    }
                }
                .textSelection(.enabled)
            }
            .type(.callout)
            .accessibilityElement(children: .combine)
        }
    }

    private var name: LocalizedStringKey {
        switch mode {
        case .always: "By itself"
        case .ask: "Asks you"
        case .never: "Never"
        }
    }

    /// `Read files, change files, commit`
    private var words: String {
        let all = rules.filter { !$0.isCommand && !$0.byYou }.map { inALine($0.what) }.joined(separator: ", ")
        return all.prefix(1).uppercased() + all.dropFirst()
    }

    /// Those with a line of their own: a command as it's written, and what
    /// you allowed.
    private var alone: [RuleAbout] { rules.filter { $0.isCommand || $0.byYou } }
}
#endif
