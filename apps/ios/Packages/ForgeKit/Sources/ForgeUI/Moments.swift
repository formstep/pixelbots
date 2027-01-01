import ForgeText
import ForgeWire

/// A shared timeline row, unchanged when the Mac's separate Activity went.
struct Moments: Hashable {
    let id: String
    let time: String
    let bot: String
    let does: String
    let about: String
    var outcome: String?
    let place: Place
    var isNow = false
    var needsYou = false

    var spoken: String { "\(time), \(bot) \(does): \(about)" }

    @MainActor
    init(now run: RunSummary, _ seen: Seen) {
        id = "run \(run.number)"
        time = seen.moment.clock(run.createdAtMs)
        bot = inALine(run.bot)
        does = run.state == .working ? "is working on" : "\(run.state.word) with"
        about = seen.title(of: run)
        place = run.card.map(Place.card) ?? .factorysChat
        isNow = true
    }

    init(_ event: Happenings.Event) {
        id = "run \(event.run)"
        (time, bot, about) = (event.clock, event.bot, event.about)
        outcome = event.outcome
        needsYou = event.kind == .needsYou
        does = switch event.kind {
        case .finished: "finished"
        case .needsYou: "needs your answer on"
        case .stuck: "got stuck on"
        }
        place = event.card.map(Place.card) ?? .factorysChat
    }
}
