import ForgeText
import SwiftUI

// How a bot's face is drawn. It stays in its place: now and then it blinks,
// looks aside, opens its mouth or twitches an ear, a little more often while
// its bot works.

extension EnvironmentValues {
    /// Whether the Mac isn't reached: nobody knows then what a bot does, and
    /// its face stands still.
    @Entry var isMacAway = false
    /// For pictures: what a face that lives does, instead of one thing after
    /// the other.
    @Entry var heldMoments: [CreatureView.Life: Creature.Moment] = [:]
}

struct CreatureView: View {
    /// What it does while you look at it.
    enum Life: Hashable {
        case still, awake, working
    }

    let look: Look
    /// How wide its room is. Its pixels are whole ones of the screen.
    let width: CGFloat
    var life = Life.still
    /// Without the empty row over it and the one under it, as beside words.
    var isTrimmed = false

    @Environment(\.displayScale) private var scale

    var body: some View {
        let pixel = Self.pixel(across: width, scale: scale)
        let side = CGFloat(Creature.side) * pixel
        let trim = isTrimmed ? pixel : 0
        Living(life: life, look: look) { moment in
            Canvas { canvas, _ in
                canvas.translateBy(x: 0, y: -trim)
                look.draw(moment, in: canvas, pixel: pixel)
            }
            .frame(width: side, height: side - 2 * trim)
        }
        .accessibilityHidden(true)
    }

    /// The largest pixel that's whole on the screen, or a whole point, and
    /// leaves the face in its room.
    static func pixel(across width: CGFloat, scale: CGFloat = 1) -> CGFloat {
        max(1, (width / CGFloat(Creature.side) * scale).rounded(.down)) / scale
    }
}

/// Draws what a face does now. It's always still with Reduce Motion and while
/// the Mac is away.
struct Living<Content: View>: View {
    let life: CreatureView.Life
    let look: Look?
    @ViewBuilder let content: (Creature.Moment) -> Content

    @Environment(\.accessibilityReduceMotion) private var isStill
    @Environment(\.isMacAway) private var isAway
    @Environment(\.heldMoments) private var held

    var body: some View {
        let times = CreatureTimes(life: isStill || isAway ? .still : life, place: look?.creature.place ?? 0)
        // One view for all, so that a face which stops isn't faded into
        // another by what changes with it.
        TimelineView(times) { context in
            content(held[times.life] ?? times.moment(at: context.date))
        }
    }
}

extension Look {
    /// Each color is one path, so that no seam shows between its pixels.
    func draw(_ moment: Creature.Moment, in canvas: GraphicsContext, pixel: CGFloat) {
        var paths: [Creature.Ink: Path] = [:]
        for (y, row) in creature.pixels(moment).enumerated() {
            for (x, ink) in row.enumerated() {
                guard let ink else { continue }
                paths[ink, default: Path()].addRect(
                    CGRect(x: CGFloat(x) * pixel, y: CGFloat(y) * pixel, width: pixel, height: pixel))
            }
        }
        let tones = CreatureTones(hue)
        for (ink, path) in paths {
            canvas.fill(path, with: .color(tones[ink]), style: FillStyle(antialiased: false))
        }
    }
}

/// When a face changes, and what it does then. Each goes through the same
/// moments, at times of its own.
struct CreatureTimes: TimelineSchedule {
    let life: CreatureView.Life
    let place: Int

    /// What it does one after the other, and for how long.
    private var turn: [(moment: Creature.Moment, lasts: TimeInterval)] {
        switch life {
        case .still: []
        case .awake: Motion.awake
        case .working: Motion.atWork
        }
    }

    private var length: TimeInterval { turn.reduce(0) { $0 + $1.lasts } }

    func moment(at date: Date) -> Creature.Moment {
        guard !turn.isEmpty else { return .still }
        var left = sinceItBegan(date)
        for (moment, lasts) in turn {
            if left < lasts { return moment }
            left -= lasts
        }
        return .still
    }

    func entries(from start: Date, mode: Mode) -> AnyIterator<Date> {
        guard !turn.isEmpty else { return AnyIterator([start].makeIterator()) }
        let began = start.addingTimeInterval(-sinceItBegan(start))
        let ends = turn.indices.map { turn[...$0].reduce(0) { $0 + $1.lasts } }
        // A little late, so that a rounded time isn't before the change.
        let changes = (0...).lazy.map { number in
            let round = Double(number / ends.count) * length
            return began.addingTimeInterval(round + ends[number % ends.count] + Motion.late)
        }
        var later = changes.drop { $0 <= start }.makeIterator()
        var isFirst = true
        return AnyIterator {
            if isFirst {
                isFirst = false
                return start
            }
            return later.next()
        }
    }

    private func sinceItBegan(_ date: Date) -> TimeInterval {
        let time = date.timeIntervalSinceReferenceDate + Double(place) * Motion.apart
        return time - (time / length).rounded(.down) * length
    }
}
