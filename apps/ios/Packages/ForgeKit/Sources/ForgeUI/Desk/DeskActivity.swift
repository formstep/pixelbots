import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// Activity on the Mac: who works now, and what happened, day by day, on one
/// line down the page. Runs, tries and routines are left out: it's for
/// somebody who wants to know what came of things.
struct DeskActivity: View {
    let store: FactoryStore
    let seen: Seen

    @Environment(\.rail) private var rail
    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        let runs = store.runs.value ?? []
        let days = seen.timeline(of: runs)
        VStack(alignment: .leading, spacing: 0) {
            if store.overview(at: seen.moment).isSpent {
                Text(verbatim: seen.told(.spent).title)
                    .type(.subheadline)
                    .foregroundStyle(Paint.text)
                    .padding(.bottom, Space.xl)
            }
            if days.isEmpty, store.runs.value != nil {
                EmptyLine("Nothing has happened yet.")
            }
            ForEach(days, id: \.name) { day in
                SectionLabel(name: day.name, isFirst: day.name == days.first?.name)
                ForEach(day.moments, id: \.id) { moment in
                    MomentRow(
                        moment: moment, look: seen.looks[moment.bot], isLast: moment.id == day.moments.last?.id)
                        .railed(moment.id)
                }
            }
            if !runs.isEmpty {
                Button { whereabouts.push(.runs) } label: { ShowMore(words: "Every run", hasLead: false) }
                    .buttonStyle(DeskRowStyle(hangs: true))
                    .padding(.top, Space.xl)
            }
        }
        .onChange(of: days, initial: true) { rail?.stops = Self.stops(days) }
    }

    /// A day's name goes to its first row.
    private static func stops(_ days: [DayOfMoments]) -> [RailPlace.Stop] {
        days.flatMap { day in
            day.moments.enumerated().map { index, moment in
                RailPlace.Stop(
                    id: moment.id, day: index == 0 ? day.name : nil,
                    spoken: index == 0 ? day.name : moment.spoken)
            }
        }
    }
}

struct DayOfMoments: Hashable {
    let name: String
    let moments: [Moments]
}

/// A row of the timeline, in words.
struct Moments: Hashable {
    let id: String
    let time: String
    let bot: String
    /// `finished`, `needs your answer`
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
        does =
            switch event.kind {
            case .finished: "finished"
            case .needsYou: "needs your answer on"
            case .stuck: "got stuck on"
            }
        place = event.card.map(Place.card) ?? .factorysChat
    }
}

/// When, who, and in one sentence what: `10:36 (face) reviewer finished
/// Refund a part of an order`.
private struct MomentRow: View {
    let moment: Moments
    let look: Look?
    let isLast: Bool

    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.measures) private var measures

    var body: some View {
        Button { whereabouts.push(moment.place) } label: {
            HStack(alignment: .top, spacing: Space.l) {
                Text(verbatim: moment.time)
                    .type(.footnote)
                    .monospacedDigit()
                    .foregroundStyle(Paint.muted)
                    .frame(minWidth: Desk.clock, minHeight: Space.lead, alignment: .leading)
                FaceView(look: look, pixel: Pixel.row, works: moment.isNow)
                VStack(alignment: .leading, spacing: 0) {
                    sentence.type(.subheadline)
                    if let under = moment.outcome {
                        Text(verbatim: under)
                            .type(.footnote)
                            .foregroundStyle(Paint.muted)
                            .lineLimit(2)
                            .padding(.top, Space.xs)
                    }
                }
                // Its first line stands level with the time and the middle of
                // the face, however long it is.
                .padding(.top, (Space.lead - measures.subheadline.line) / 2)
                .multilineTextAlignment(.leading)
                Spacer(minLength: 0)
            }
            .padding(.vertical, Space.xs)
            // The line from this face to the next one.
            .background(alignment: .topLeading) {
                if !isLast {
                    Rectangle()
                        .fill(Paint.raised)
                        .frame(width: Desk.divide)
                        .padding(.top, Space.lead + Space.xs)
                        // Over the room under this row and over the next one's face.
                        .padding(.bottom, -Space.m)
                        .padding(.leading, Desk.clock + Space.l + (Space.lead - Desk.divide) / 2)
                }
            }
        }
        .buttonStyle(DeskRowStyle(hangs: true))
        .accessibilityElement(children: .combine)
    }

    private var sentence: Text {
        let who = Text(verbatim: "\(moment.bot) \(moment.does)").foregroundStyle(Paint.muted)
        let what = Text(verbatim: moment.about).foregroundStyle(Paint.text).fontWeight(.semibold)
        return Text("\(who) \(what)")
    }
}

extension Seen {
    /// What Activity tells: those at work first, as a day of their own, then
    /// what happened, day by day. The iPhone app's page is made of the same.
    func timeline(of runs: [RunSummary]) -> [DayOfMoments] {
        let now = working(runs).map { Moments(now: $0, self) }
        let past = Happenings(runs: runs, store.leader, at: moment).days
        return (now.isEmpty ? [] : [DayOfMoments(name: "Now", moments: now)])
            + past.map { DayOfMoments(name: $0.name, moments: $0.events.map(Moments.init)) }
    }

    /// Those that go on by themselves; one that asks you is told of below.
    fileprivate func working(_ runs: [RunSummary]) -> [RunSummary] {
        runs.filter { $0.isActive && $0.standing != .known(.asksYou) }
            .sorted { $0.number < $1.number }
    }

    fileprivate func title(of run: RunSummary) -> String {
        switch Work(run, store.leader) {
        case .card(let number, let title): title ?? "#\(number)"
        case .words(let words): words
        }
    }
}
