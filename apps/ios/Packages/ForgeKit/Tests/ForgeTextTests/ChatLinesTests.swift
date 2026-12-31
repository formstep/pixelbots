import Foundation
import Testing

@testable import ForgeText
@testable import ForgeWire

private let moment: Moment = {
    var calendar = Calendar(identifier: .gregorian)
    calendar.timeZone = .gmt
    return Moment(Date(timeIntervalSince1970: 1_798_109_040), calendar: calendar)
}()
private let now = 1_798_109_040_000

private func message(
    _ id: String, _ kind: Word<AuthorKind> = .known(.bot), run: String? = nil, reply: Int? = nil,
    ago hours: Int = 0, asks: Int? = nil
) -> MessageInfo {
    MessageInfo(
        id: id, author: "qa", authorKind: kind, text: id, tsMs: now - hours * 3_600_000,
        runId: run, reply: reply,
        approval: asks.map { ApprovalNotice(asks: .init(id: $0, what: "qa asks you")) })
}

private func run(
    _ status: RunStatus, error: String? = nil, id: String = "r", after ms: Int = 0
) -> RunSummary {
    var run = RunSummary(
        number: 1, bot: "qa", channel: "#1", status: .known(status), standing: .other("x"),
        createdAtMs: now + ms, updatedAtMs: now, error: error)
    run.id = id
    return run
}

private func shown(
    _ messages: [MessageInfo], _ runs: [RunSummary] = [], waiting: Set<Int> = [],
    folds: Bool = false, writing: [(id: String, run: String)] = [], spots: [String: Spot] = [:]
) -> [String] {
    chatLines(
        ChatWords(messages, writing: writing, spots: spots), runs: runs, waiting: waiting,
        foldsRuns: folds, at: moment
    ).map { line in
        switch line {
        case .day(let day): day
        case .yours(let message): "you \(message.id)"
        case .bots(let message, let earlier): "bot \((earlier + [message]).map(\.id))"
        case .writing(let id): "writing \(id)"
        case .live(let run, let isNamed): "live \(run.id)\(isNamed ? " named" : "")"
        case .forges(let message): "forge \(message.id)"
        case .asks(_, let id, let what): "asks \(id) \(what)"
        case .ended(let run): "ended \(run.status.text)"
        }
    }
}

@Test func aChatHasALineForEachDay() {
    let messages = [
        message("a", ago: 24 * 40), message("b", ago: 24), message("c", ago: 23),
        message("d", .known(.you), ago: 2), message("e"),
    ]
    #expect(
        shown(messages) == [
            "14 November", "bot [\"a\"]", "Yesterday", "bot [\"b\"]", "bot [\"c\"]", "Today",
            "you d", "bot [\"e\"]",
        ])
}

/// A reply keeps its place, also where it's done after midnight and what
/// stands under it is from before.
@Test func noDayComesBackUnderALaterOne() {
    var (early, late, reply) = (message("a", ago: 12), message("b", ago: 11), message("c", ago: 1))
    (early.seq, late.seq, reply.seq) = (1, 2, 3)
    let spots = ["c": Spot(after: 1, place: 1)]
    #expect(
        shown([early, late, reply], spots: spots)
            == ["Yesterday", "bot [\"a\"]", "Today", "bot [\"c\"]", "bot [\"b\"]"])
}

@Test func yourShellIsntShownAndWhatIsntKnownIsForges() {
    let messages = [message("a", .known(.shell)), message("b", .other("robot"))]
    #expect(shown(messages) == ["Today", "forge b"])
}

@Test func theNoticeOfAnAskIsOneOnlyWhileItWaits() {
    let asks = message("a", .known(.forge), asks: 7)
    #expect(shown([asks], waiting: [7]) == ["Today", "asks 7 qa asks you"])
    #expect(shown([asks], waiting: [8]) == ["Today", "forge a"])
}

@Test func aRunThatEndedShortSaysSoUnderItsLastMessage() {
    let messages = [message("a", run: "r", reply: 0), message("b", run: "r", reply: 1)]
    #expect(
        shown(messages, [run(.cancelled)])
            == ["Today", "bot [\"a\"]", "bot [\"b\"]", "ended cancelled"])
    #expect(shown(messages, [run(.running)]).last == "live r")
    // forged's own notice says why it failed, and once is enough.
    let told = messages + [message("c", .known(.forge), run: "r")]
    #expect(shown(told, [run(.failed)]).last == "forge c")
}

@Test func onACardARunThatEndedIsItsLastMessage() {
    let messages = [message("a", run: "r", reply: 0), message("b", run: "r", reply: 1)]
    #expect(shown(messages, [run(.completed)], folds: true) == ["Today", "bot [\"a\", \"b\"]"])
    #expect(
        shown(messages, [run(.running)], folds: true)
            == ["Today", "bot [\"a\"]", "bot [\"b\"]", "live r"])
}

/// Two runs at once: each has its own line, under its own words, or its name
/// at the end while it has none.
@Test func aRunThatGoesOnSaysSoUnderItsOwnWords() {
    let numbered = { (seq: Int, id: String, kind: AuthorKind, run: String?) in
        var one = message(id, .known(kind), run: run, reply: run == nil ? nil : 0)
        one.seq = seq
        return one
    }
    let (ops, lead) = (run(.running), run(.running, id: "s", after: 5))
    let asked = [numbered(1, "a", .you, nil), numbered(2, "b", .you, nil)]
    let began = ["r/0": Spot(after: 1, place: 1), "s/0": Spot(after: 2, place: 2)]
    #expect(
        shown(asked, [lead, ops], writing: [("r/0", "r")], spots: began)
            == ["Today", "you a", "writing r/0", "live r", "you b", "live s named"])
    #expect(
        shown(asked, [lead, ops], writing: [("r/0", "r"), ("s/0", "s")], spots: began)
            == ["Today", "you a", "writing r/0", "live r", "you b", "writing s/0", "live s"])
    // The first is a message now, the newest, and stays where it was read.
    let done = asked + [numbered(3, "c", .bot, "r")]
    #expect(
        shown(done, [lead], writing: [("s/0", "s")], spots: began)
            == ["Today", "you a", "bot [\"c\"]", "you b", "writing s/0", "live s"])
    // With no word from either, the one that began first is first.
    #expect(shown(asked, [lead, ops]).suffix(2) == ["live r named", "live s named"])
    // An ask of the run's is the last it said.
    var asks = numbered(4, "d", .forge, "r")
    asks.approval = ApprovalNotice(asks: .init(id: 7, what: "qa asks you"))
    #expect(
        shown(done + [asks], [ops], waiting: [7]).suffix(2) == ["asks 7 qa asks you", "live r"])
}

@Test func howLongIsReadInWholeWords() {
    #expect(["1 s", "5 s", "2 min", "3 h"].map(aloud(lasted:)) == [
        "1 second", "5 seconds", "2 minutes", "3 hours",
    ])
}

@Test func howARunEndedIsSaidShort() {
    #expect(run(.cancelled).ending(stoppedHere: now, moment) == "you stopped it at 10:44")
    #expect(run(.cancelled).ending(stoppedHere: nil, moment) == "10:44")
    let failed = run(.failed, error: "cargo test\nexited 101")
    #expect(failed.ending(stoppedHere: nil, moment) == "cargo test exited 101")
    #expect(run(.interrupted).ending(stoppedHere: nil, moment) == "resume it on your Mac")
    #expect(run(.interrupted).ending(stoppedHere: nil, moment, isHere: true) == "it can go on")
}

// MARK: The line over the prompt

private func preview(
    _ runs: [(String, Int?)] = [], named: Bool = true, note: String? = nil, unknown: [String] = []
) -> PostPreview {
    PostPreview(
        mentioned: named && !runs.isEmpty, channel: "all",
        runs: runs.map { PlannedRun(bot: $0.0, card: $0.1) }, note: note, unknownMentions: unknown)
}

private func says(_ text: String, _ place: Writing, _ preview: PostPreview? = nil) -> String? {
    Starts.writing(text, place, preview, .bot(lead))?.words
}

@Test func theLineOverThePromptSaysWhoStarts() {
    let designer = preview([("designer", 62)])
    #expect(says("x", .page, designer) == "Sending starts designer, on #62")
    #expect(
        says("x", .page, preview([("qa", nil), ("ops", nil)]))
            == "Sending starts qa and ops, in the factory's chat")
    #expect(says("x", .page, preview()) == "Sending starts no bot. Name one with @.")
    #expect(says("x", .factorysChat, preview(unknown: ["desinger"])) == "No bot is called @desinger.")
    #expect(
        says("x", .project, preview([("lead", nil)])) == "Sending starts lead",
        "in the project it's written in")
    #expect(
        says("x", .card(.open, bot: "qa"), preview(note: "qa reads it")) == "qa reads it")
}

/// Your words answer whether the card is done only if they're for its bot.
@Test(arguments: [
    (Writing.Card.finished, "Not yet", "developer", 61), (.missed, "Not yet", "designer", 62),
])
func onACardThatAsksTheLineSaysWhatYourWordsAnswer(
    card: Writing.Card, begins: String, bot: String, number: Int
) {
    let place = Writing.card(card, bot: bot)
    let goesOn = "\(begins): \(bot) works on with what you write"
    #expect(says("x", place, preview([(bot, number)], named: false)) == goesOn)
    #expect(says("@\(bot) x", place, preview([(bot, number)])) == goesOn)
    #expect(says("@qa x", place, preview([("qa", nil)])) == "Sending starts qa")
    #expect(
        says("@qa @\(bot) x", place, preview([("qa", nil), (bot, number)]))
            == "Sending starts qa and \(bot)")
    // A card with no bot of its own is the lead's to answer.
    #expect(
        says("x", .card(card, bot: nil), preview([("lead", nil)], named: false))
            == "\(begins): lead works on with what you write")
}

/// How forged says a card stands comes before its column, and its run's
/// status tells nothing: a workflow may go on after a run has ended.
@Test(arguments: CardColumn.allCases, [nil] + Stands.allCases.map(Optional.some))
func whatWritingToACardDoesComesFromHowItStands(column: CardColumn, standing: Stands?) {
    let card = CardInfo(
        number: 1, column: .known(column), title: "x", priority: .known(.normal), updatedAtMs: 0,
        standing: standing.map(Word.known),
        run: CardRun(number: 1, bot: "qa", status: .known(.completed)))
    let expected: Writing.Card =
        switch standing {
        case .didntComeIn: .missed
        case .finished: .finished
        case .comingIn: .note
        case nil where column == .review: .finished
        default: [.backlog, .ready, .done].contains(column) ? .note : .open
        }
    #expect(card.writing(isAsked: false) == expected)
    #expect(card.writing(isAsked: true) == (standing == .didntComeIn ? .missed : .finished))
}

@Test func whatGoesWithoutSayingIsntSaid() {
    #expect(says("x", .factorysChat, preview([("lead", nil)])) == nil)
    #expect(says("x", .factorysChat, preview([("ops", nil)])) == "Sending starts ops")
    #expect(says("x", .page, preview([("lead", nil)]))
            == "Sending starts lead, in the factory's chat")
    #expect(says(" \n", .page, preview([("lead", nil)])) == nil)
    #expect(says("x", .page, nil) == nil, "the Mac hasn't said")
}

@Test func whatIsWrongWithTheTextIsSaidWithoutTheMac() {
    #expect(says("/loop", .factorysChat) == nil)
    #expect(says("!ls", .factorysChat) == nil)
    #expect(says("/loop", .page, preview([("ops", nil)])) == "Sending starts ops, in the factory's chat")
    let long = String(repeating: "x", count: Starts.most + 1)
    #expect(says(long, .factorysChat) == "A message is at most 100,000 characters.")
}

@Test func whatWasSentSaysWhereItsAnswerIs() {
    #expect(
        Starts.sent(["lead"], "in the factory's chat").words
            == "lead is on it · its answer is in the factory's chat")
    #expect(
        Starts.sent(["developer"], "on #85", isBusy: true).words
            == "developer reads it when its run ends · its answer is on #85")
    #expect(
        Starts.sent(["qa", "ops"], "in the chat").words
            == "qa and ops are on it · their answers are in the chat")
    #expect(Starts.sent([], "in the chat").words == "It's in the chat")
}

@Test func theBotsYouMayMeanStandThereWhileYouNameOne() {
    let bots = ["developer", "designer", "qa"]
    #expect(mentioned(in: "Hi @de", bots: bots) == ["developer", "designer"])
    #expect(mentioned(in: "@", bots: bots) == bots)
    #expect(mentioned(in: "@qa", bots: bots) == [], "it's whole")
    #expect(mentioned(in: "@qa ", bots: bots) == [])
    #expect(mentioned(in: "a@d", bots: bots) == [])
    #expect(mentioning("designer", in: "Hi @de") == "Hi @designer ")
}
