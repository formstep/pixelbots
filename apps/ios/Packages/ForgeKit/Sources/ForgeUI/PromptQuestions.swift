import ForgeStore
import ForgeText
import SwiftUI

/// Shared question chrome in the prompt's slot. Later leaves the prompt and
/// its draft untouched. The phone can adopt this without a second ask view.
struct PromptQuestions<Prompt: View>: View {
    let context: QuestionContext
    let isWriting: Bool
    let room: CGFloat
    @ViewBuilder let prompt: Prompt

    @State private var wordsAreEmpty = true
    @State private var workNoticeHeight: CGFloat = 0
    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.measures) private var measures
    @Environment(\.isDesk) private var isDesk
    @Environment(\.factoryWorkSession) private var workSession

    var body: some View {
        let queue = whereabouts.questions(in: context.store)
        let items = QuestionItem.all(in: context.store)
        let ids = items.map(\.id)
        VStack(spacing: Space.m) {
            if let problem = context.store.asks.problem {
                FailureLine(words: flowing(problem)) { context.store.retry([.asks]) }
                    .padding(.horizontal, Space.l)
            }
            if let id = queue.shown, let item = items.first(where: { $0.id == id }) {
                if let work = workSession?.shownWork, work.isPaused || work.problem != nil {
                    VStack(spacing: 0) {
                        WorkProblemLine()
                        WorkPauseLine()
                    }
                    .padding(.horizontal, isDesk ? Space.l : Phone.dockInset)
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: {
                        workNoticeHeight = $0 + Space.m
                    }
                    .onDisappear { workNoticeHeight = 0 }
                }
                panel(item, queue)
                    .padding(.horizontal, Space.l)
                    .id(id)
            } else {
                if !items.isEmpty {
                    Button { queue.open() } label: {
                        HStack(spacing: Space.s) {
                            Symbol.waits.drawn(marking: .subheadline, measures)
                                .foregroundStyle(Paint.onAccent).accessibilityHidden(true)
                            Text(verbatim: "\(items.count) \(items.count == 1 ? "question waits" : "questions wait")")
                                .type(.subheadlineSemibold)
                        }
                        .foregroundStyle(Paint.onAccent)
                        .padding(.horizontal, Space.l)
                        .frame(minHeight: Space.tap)
                        .background(Paint.accentFill, in: .capsule)
                    }
                    .buttonStyle(.plain)
                    .lighterWhenOver(.onAccent)
                }
                prompt
            }
        }
        .onChange(of: ids, initial: true) { queue.update(ids, isWriting: isWriting) }
        .onChange(of: context.store.answers.lastTaken) { _, taken in
            guard let taken, taken.factory == context.store.id else { return }
            let how = switch taken.answer {
            case .once: "yes"
            case .deny: "no"
            case .choice(let number): "choice \(number)"
            case .words: "in your own words"
            }
            let who = taken.ask.requestedBy == "forge" ? "Pixelbots" : inALine(taken.ask.requestedBy)
            let doneCard: Int? = if case .done(let done) = taken.ask.ask, taken.answer == .once { done.card } else { nil }
            record("You answered \(who): \(how)", ask: taken.ask.id, doneCard: doneCard)
        }
        .onChange(of: whereabouts.wantsQuestions, initial: true) { _, wants in
            if wants {
                queue.open(whereabouts.ask.map(QuestionID.ask))
                whereabouts.ask = nil
                whereabouts.wantsQuestions = false
            }
        }
        .onChange(of: whereabouts.ask, initial: true) { _, ask in
            if let ask { queue.open(.ask(ask)); whereabouts.ask = nil }
        }
        .onChange(of: whereabouts.leftRun, initial: true) { _, number in
            if let number { queue.open(.run(number)); whereabouts.leftRun = nil }
        }
    }

    private func record(_ words: String, ask: Int, doneCard: Int? = nil) {
        let last = context.store.chat(.lead).messages.last
        let after = last.map { $0.authorKind == .known(.bot) ? $0.replyId : $0.id }
        whereabouts.questions(in: context.store).record(words, ask: ask, after: after, doneCard: doneCard)
    }

    private func panel(_ item: QuestionItem, _ queue: Questions) -> some View {
        VStack(alignment: .leading, spacing: Space.l) {
            HStack(spacing: Space.s) {
                if queue.ids.count > 1 {
                    Button { queue.move(-1) } label: {
                        Symbol.back.drawn(beside: .subheadline, measures)
                            .frame(width: Space.tap, height: Space.tap).contentShape(.rect)
                    }
                        .hovered(wider: 0, taller: 0)
                        .disabled(queue.index == 0)
                        .accessibilityLabel("Previous question")
                    Text(verbatim: queue.position).type(.footnote).foregroundStyle(Paint.muted)
                    Button { queue.move(1) } label: {
                        Symbol.opens.drawn(beside: .subheadline, measures)
                            .frame(width: Space.tap, height: Space.tap).contentShape(.rect)
                    }
                        .hovered(wider: 0, taller: 0)
                        .disabled(queue.index == queue.ids.count - 1)
                        .accessibilityLabel("Next question")
                }
                Spacer(minLength: 0)
                Button { queue.later() } label: {
                    Text("Later").type(.subheadlineSemibold)
                        .frame(minWidth: Space.tap, minHeight: Space.tap).contentShape(.rect)
                }
                .hovered(wider: 0, taller: 0)
            }
            .buttonStyle(.plain)
            .foregroundStyle(Paint.muted)
            .frame(minHeight: Space.tap)
            question(item)
        }
        .padding(Space.l)
        .background(Paint.panel, in: .rect(cornerRadius: Corner.field))
        .overlay { RoundedRectangle(cornerRadius: Corner.field).strokeBorder(Paint.fieldEdge, lineWidth: Space.hair) }
        .onChange(of: queue.shown) { wordsAreEmpty = true }
        #if os(macOS)
            .background {
                KeyListener { event, window in
                    guard !context.store.answerInteraction.isEnlarged, window.sheetParent == nil,
                        event.modifierFlags.intersection([.command, .option, .control, .shift]).isEmpty else { return false }
                    switch event.keyCode {
                    case 53: queue.later(); return true
                    case 123 where wordsAreEmpty: queue.move(-1); return true
                    case 124 where wordsAreEmpty: queue.move(1); return true
                    default: return false
                    }
                }
            }
        #endif
    }

    @ViewBuilder private func question(_ item: QuestionItem) -> some View {
        switch item {
        case .ask(let ask):
            QuestionAsk(info: ask, store: context.store, seen: context.seen,
                        room: max(0, room - workNoticeHeight - Space.tap - Space.l * 3)) {
                wordsAreEmpty = $0
            } answered: { line, doneCard in
                record(line, ask: ask.id, doneCard: doneCard)
            }
        case .work(let left):
            #if os(macOS)
                if isDesk {
                    DeskLeftRun(left: left, store: context.store, seen: context.seen, isInPrompt: true)
                } else {
                    PhoneLeftWork(left: left, store: context.store, seen: context.seen)
                }
            #else
                PhoneLeftWork(left: left, store: context.store, seen: context.seen)
            #endif
        }
    }
}
