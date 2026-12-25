import ForgeText
import SwiftUI

/// A bot's spark in a list: the terminal's character in one cell. It says
/// who; what the bot does is the second line's to say.
struct Spark: Hashable {
    /// None for a bot the factory no longer has.
    var look: Look?
    /// Whether its bot is known to work now.
    var works = false

    private static let gone: Character = "·"
    /// How long each frame of the spin stands, as in the terminal.
    static let frame: TimeInterval = 0.22

    /// Whether it spins: a turning spark says "now", so it stands still for
    /// a bot that doesn't work, and with Reduce Motion.
    func spins(isStill: Bool) -> Bool {
        works && look != nil && !isStill
    }

    func shown(at date: Date, isStill: Bool) -> Character {
        guard spins(isStill: isStill) else { return look?.center ?? Self.gone }
        let frames = Int(date.timeIntervalSinceReferenceDate / Self.frame)
        return Sparks.spin[frames % Sparks.spin.count]
    }

    var paint: Paint {
        look.map { Paint($0.hue) } ?? .muted
    }
}

/// VoiceOver passes over it: the row says who.
struct SparkView: View {
    let spark: Spark

    @Environment(\.accessibilityReduceMotion) private var isStill

    var body: some View {
        if spark.spins(isStill: isStill) {
            TimelineView(.periodic(from: .now, by: Spark.frame)) { timeline in
                cell(at: timeline.date)
            }
        } else {
            cell(at: .now)
        }
    }

    private func cell(at date: Date) -> some View {
        Cell(character: spark.shown(at: date, isStill: isStill), paint: spark.paint)
    }
}

/// A project's lead: the `#` its name has in a bar, no louder than the name.
struct ProjectLead: View {
    var body: some View {
        LeadSymbol(symbol: .project)
    }
}

/// One character, as wide as every other whatever it is, so names line up.
private struct Cell: View {
    let character: Character
    let paint: Paint

    @Environment(\.measures) private var measures

    var body: some View {
        Text(verbatim: String(character))
            .font(measures.spark())
            .foregroundStyle(paint)
            .fixedSize()
            .frame(width: measures.lead, height: measures.line)
            .accessibilityHidden(true)
    }
}
