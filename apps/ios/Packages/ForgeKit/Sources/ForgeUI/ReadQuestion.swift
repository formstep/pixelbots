import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// Bounded content, followed by canonical answers. Growing content (such as
/// a result that just loaded) invalidates proof of seeing its earlier end.
struct ReadQuestion: View {
    let info: ApprovalInfo
    let store: FactoryStore
    let seen: Seen
    let room: CGFloat
    let hasChanged: Bool
    let wordsChanged: @MainActor (Bool) -> Void
    let answered: (String) -> Void

    @State private var reading = QuestionReading()
    @State private var isAtEnd = false
    @State private var contentHeight: CGFloat = 0
    @State private var answersHeight: CGFloat = 0
    @Environment(\.measures) private var measures
    @Environment(\.isDesk) private var isDesk

    private var answersRoom: CGFloat { min(answersHeight, max(0, room - measures.line - Space.l)) }

    private var answerer: Giving {
        var giving = isDesk && store.isHere ? Giving() : Giving(info, in: store)
        let changed = giving.wordsChanged
        giving.wordsChanged = { empty in changed(empty); wordsChanged(empty) }
        giving.isInPrompt = true
        let give = giving.give
        giving.give = { answer in
            guard canAnswerNow, store.answerInteraction.allows(answer.interaction, to: info.id) else { return }
            give(answer)
        }
        return giving
    }

    private var canAnswerNow: Bool {
        guard !store.answerInteraction.isEnlarged, reading.allows(info), !seen.isAway, store.isConnected,
            store.asks.value?.contains(info) == true else { return false }
        if !isDesk, case .done(let done) = info.ask {
            return PhoneAskedResult.isSettled(done, in: store)
        }
        return true
    }

    @ViewBuilder private func phoneReplies(_ page: AskPage, _ giving: Giving, _ canAnswer: Bool) -> some View {
        if !isDesk, case .done(let done) = info.ask {
            PhoneDoneAnswers(done: done, page: page, store: store, giving: giving, isOn: canAnswer, isAway: seen.isAway)
        } else {
            AskReplies(page: page, giving: giving, isOn: canAnswer, isAway: seen.isAway)
        }
    }

    var body: some View {
        let giving = answerer
        let page = AskPage(info, store.place(of: info), store.leader, seen.moment)
            .on(giving.way).withQuotedReasons
        let canAnswer = canAnswerNow
        VStack(alignment: .leading, spacing: Space.l) {
            ScrollView {
                VStack(alignment: .leading, spacing: Space.l) {
                    AskView(
                        page: page, look: page.bot.flatMap { seen.looks[$0] }, talk: nil,
                        isOn: false, giving: giving, hasAnswersUnder: true)
                    #if os(macOS)
                        if isDesk, store.isHere, case .done(let done) = info.ask {
                            DeskAskedResult(store: store, done: done, run: info.run)
                        }
                    #endif
                    if !isDesk, case .done(let done) = info.ask {
                        PhoneAskedResult(store: store, done: done, run: info.run)
                    }
                }
                .padding(.trailing, Space.xs)
                .fixedSize(horizontal: false, vertical: true)
                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { contentHeight = $0 }
            }
            .frame(height: min(contentHeight, max(0, room - answersRoom - Space.l)))
            .scrollBounceBehavior(.basedOnSize)
            .onScrollGeometryChange(for: QuestionEdge.self) { geometry in
                QuestionEdge(
                    height: geometry.contentSize.height,
                    isAtEnd: geometry.containerSize.height > Space.hair && geometry.contentSize.height > Space.hair
                        && geometry.contentOffset.y + geometry.containerSize.height
                            >= geometry.contentSize.height + geometry.contentInsets.bottom - Space.hair)
            } action: { old, now in
                if old.height != now.height { reading.needsNewEnd(of: info) }
                isAtEnd = now.isAtEnd
                if now.isAtEnd { reading.sawEnd(of: info) }
            }
            // Long choices or a growing draft must not crowd out the last
            // readable line of what the answer covers. Short answers don't scroll.
            ScrollView {
                VStack(alignment: .leading, spacing: Space.l) {
                    if hasChanged || giving.standing.hasChanged {
                        Text("This ask changed. Read it again.").type(.footnote).foregroundStyle(Paint.muted)
                    }
                    if !reading.allows(info) {
                        Text("Read to the end before answering.").type(.footnote).foregroundStyle(Paint.muted)
                    }
                    #if os(macOS)
                        if isDesk, store.isHere {
                            DeskAnswers(
                                info: info, store: store, isOn: canAnswer, accepts: { canAnswerNow },
                                wordsChanged: wordsChanged, answered: answered)
                        } else {
                            phoneReplies(page, giving, canAnswer)
                        }
                    #else
                        phoneReplies(page, giving, canAnswer)
                    #endif
                }
                .fixedSize(horizontal: false, vertical: true)
                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { answersHeight = $0 }
            }
            .frame(height: answersRoom)
            .scrollBounceBehavior(.basedOnSize)
        }
        .task {
            reading.begin(info)
            if isAtEnd { reading.sawEnd(of: info) }
            #if os(macOS)
                try? await Task.sleep(for: Desk.rest)
            #else
                try? await Task.sleep(for: .seconds(2))
            #endif
            if !Task.isCancelled { reading.rested(info) }
        }
    }
}
