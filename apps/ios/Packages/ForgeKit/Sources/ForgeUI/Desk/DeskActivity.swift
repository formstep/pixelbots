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

    var body: some View {
        let runs = store.runs.value ?? []
        let days = days(runs)
        VStack(alignment: .leading, spacing: Space.xxl) {
            if store.overview(at: seen.moment).isSpent {
                Text(verbatim: seen.told(.spent).title)
                    .type(.subheadline)
                    .foregroundStyle(Paint.text)
            }
            if days.isEmpty, store.runs.value != nil {
                EmptyLine("Nothing has happened yet.")
            }
            ForEach(days, id: \.name) { day in
                VStack(alignment: .leading, spacing: 0) {
                    Text(verbatim: day.name)
                        .type(.headline)
                        .foregroundStyle(Paint.text)
                        .padding(.leading, Desk.rowIn)
                        .padding(.bottom, Space.m)
                        .accessibilityAddTraits(.isHeader)
                    ForEach(day.moments, id: \.id) { moment in
                        MomentRow(
                            moment: moment, look: seen.looks[moment.bot],
                            isLast: moment.id == day.moments.last?.id)
                            .railed(moment.id)
                    }
                }
            }
            if !runs.isEmpty {
                Opening(place: .runs, spoken: "Every run") {
                    Text("Every run")
                        .type(.subheadline)
                        .foregroundStyle(Paint.muted)
                        .padding(.vertical, Space.s)
                }
                .padding(.leading, Desk.rowIn)
            }
        }
        .onChange(of: days, initial: true) { rail?.stops = Self.stops(days) }
    }

    /// Those at work first, as a day of their own.
    private func days(_ runs: [RunSummary]) -> [DayOfMoments] {
        let now = seen.working(runs).map { Moments(now: $0, seen) }
        let past = Happenings(runs: runs, store.leader, at: seen.moment).days
        return (now.isEmpty ? [] : [DayOfMoments(name: "Now", moments: now)])
            + past.map { DayOfMoments(name: $0.name, moments: $0.events.map(Moments.init)) }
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

private struct DayOfMoments: Hashable {
    let name: String
    let moments: [Moments]
}

/// A row of the timeline, in words.
private struct Moments: Hashable {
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

    var body: some View {
        Button { whereabouts.push(moment.place) } label: {
            HStack(alignment: .top, spacing: Space.l) {
                Text(verbatim: moment.time)
                    .type(.footnote)
                    .monospacedDigit()
                    .foregroundStyle(Paint.muted)
                    .frame(minWidth: Desk.clock, minHeight: Desk.tile, alignment: .leading)
                FaceView(look: look, pixel: Pixel.tab, isLooking: moment.isNow)
                    .frame(width: Desk.tile, height: Desk.tile)
                VStack(alignment: .leading, spacing: Space.xs) {
                    sentence
                        .type(.subheadline)
                        .frame(minHeight: Desk.tile)
                    if let under = moment.outcome {
                        Text(verbatim: under)
                            .type(.footnote)
                            .foregroundStyle(Paint.muted)
                            .lineLimit(2)
                    }
                }
                .multilineTextAlignment(.leading)
                Spacer(minLength: 0)
            }
            .padding(.vertical, Space.s)
            // The line from this face to the next one.
            .background(alignment: .topLeading) {
                if !isLast {
                    Rectangle()
                        .fill(Paint.raised)
                        .frame(width: Desk.divide)
                        .padding(.top, Desk.tile + Space.s + Space.xs)
                        .padding(.bottom, -Space.xs)
                        .padding(.leading, Desk.clock + Space.l + (Desk.tile - Desk.divide) / 2)
                }
            }
        }
        .buttonStyle(DeskRowStyle())
        .accessibilityElement(children: .combine)
    }

    private var sentence: Text {
        let who = Text(verbatim: "\(moment.bot) \(moment.does)").foregroundStyle(Paint.muted)
        let what = Text(verbatim: moment.about).foregroundStyle(Paint.text).fontWeight(.semibold)
        return Text("\(who) \(what)")
    }
}

extension Seen {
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
