import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// A correction is another instruction in chat. Never replay the old text
/// (which can mention a bot), change an approval or send with a tap.
enum ChatRevision: Equatable {
    case answer(Int)
    case message(Int, card: Int?)

    var beginning: String {
        switch self {
        case .answer(let id): "I’ve changed my decision on request \(id). Instead, "
        case .message(let seq, let card):
            "Replace my instruction in message \(seq)\(card.map { " about #\($0)" } ?? ""). Instead, "
        }
    }

    @MainActor
    func prepare(in store: FactoryStore, at place: Whereabouts) -> String? {
        let chat = store.chat(.lead)
        guard chat.draft.isEmpty || chat.draft.hasPrefix(beginning) else {
            return "Finish your draft first. Your message is still in the chat box."
        }
        #if os(macOS)
        if place.deskFile != nil { return "Remove the attached file before starting a new instruction." }
        #endif
        guard place.questions(in: store).shown == nil, place.answers == nil else {
            return "Finish the open question or choose Later first."
        }
        if chat.draft.isEmpty { chat.draft = beginning }
        place.writeHere(on: .lead)
        return nil
    }
}

extension MessageInfo {
    /// A bot quoting a receipt, or an ask that expired, isn't a decision.
    var decisionID: Int? {
        guard authorKind == .known(.forge) else { return nil }
        if let id = approval?.answers?.id { return id }
        guard let ended, case .answered(let answer, _) = ended.how,
              ["once", "run", "mac", "team", "deny"].contains(answer)
        else { return nil }
        return approval?.asks?.id
    }
}

/// History can replay both a question and its answer after an immediate
/// local acknowledgment. Index them once, keeping one receipt in its place.
struct ChatDecisions {
    var questions: [Int: String] = [:]
    var receipts: [String?: [QuestionReceipt]] = [:]

    init(messages: [MessageInfo], lines: [ChatLine], local: [QuestionReceipt], results: ChatResults) {
        for message in messages where message.authorKind == .known(.forge) && message.ended?.kind == "question" {
            if let ask = message.approval?.asks, message.decisionID != nil {
                questions[ask.id] = inALine(ask.what)
            }
        }
        guard !local.isEmpty else { return }
        var answered = Set<Int>()
        var anchors = Set<String>()
        for line in lines {
            anchors.insert(line.id)
            if case .forges(let message) = line, let id = message.decisionID { answered.insert(id) }
        }
        for item in local where !answered.contains(item.id) && item.doneCard.map(results.cards.contains) != true {
            // A notice used as the anchor may itself have been folded away.
            let after = item.after.flatMap { anchors.contains($0) ? $0 : lines.last?.id }
            receipts[after, default: []].append(item)
        }
    }
}

struct ChatDecision: View {
    let id: Int
    let words: String
    var question: String?
    var time: String?
    let revise: (ChatRevision) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: Space.m) {
            ViewThatFits(in: .horizontal) {
                HStack(alignment: .firstTextBaseline, spacing: Space.s) {
                    title
                    Spacer(minLength: 0)
                    timestamp
                }
                VStack(alignment: .leading, spacing: Space.xs) {
                    title
                    timestamp
                }
            }
            VStack(alignment: .leading, spacing: Space.xs) {
                if let question { ForgeLine(words: question) }
                let answer = Text(verbatim: flowing(words))
                answer
                    .type(.headline)
                    .foregroundStyle(Paint.text)
                    .fixedSize(horizontal: false, vertical: true)
                    .textSelection(.enabled)
                    // A selectable Mac label also exposes its backing text
                    // view. Announce this decision just once.
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel(answer)
                    .accessibilityAddTraits(.isStaticText)
            }
            Button { revise(.answer(id)) } label: {
                ChatActionLabel(title: "Change decision")
            }
            .buttonStyle(.plain)
            .lighterWhenOver(.onAccent)
            .accessibilityHint("Draft a new instruction. Past actions and permissions stay the same.")
        }
        .padding(Space.l)
        .background(Paint.panel, in: .rect(cornerRadius: Corner.bubble))
        .overlay { RoundedRectangle(cornerRadius: Corner.bubble).strokeBorder(Paint.fieldEdge, lineWidth: Space.hair) }
    }

    private var title: some View {
        Text("Decision").type(.subheadlineSemibold).foregroundStyle(Paint.muted)
            .accessibilityAddTraits(.isHeader)
    }

    @ViewBuilder private var timestamp: some View {
        if let time { Text(verbatim: time).type(.footnote).foregroundStyle(Paint.muted) }
    }
}

/// A single action at the leading edge of a decision or result.
struct ChatActionLabel: View {
    let title: LocalizedStringKey
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        Text(title)
            .type(.subheadlineSemibold)
            .foregroundStyle(Paint.onAccent)
            .multilineTextAlignment(.center)
            .fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, Space.l)
            .padding(.vertical, Space.s)
            .frame(minHeight: Space.tap)
            .background(Paint.accentFill, in: .rect(cornerRadius: size.isAccessibilitySize ? Corner.field : Space.tap / 2))
            .contentShape(.rect)
    }
}
