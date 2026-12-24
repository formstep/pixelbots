import ForgeText
import SwiftUI

/// The lead of a bot's row: its spark with a cell either side, whose shape
/// says what the bot does. VoiceOver passes over it: the row says it.
struct AvatarView: View {
    let avatar: Avatar

    @Environment(\.measures) private var measures
    @Environment(\.accessibilityReduceMotion) private var isStill

    /// One frame of the spin, as in the terminal.
    static let frame: TimeInterval = 0.22

    var body: some View {
        HStack(spacing: 0) {
            side(avatar.before)
            if avatar.spins && !isStill {
                TimelineView(.periodic(from: .now, by: Self.frame)) { timeline in
                    center(Self.spinning(at: timeline.date))
                }
            } else {
                center(avatar.center)
            }
            side(avatar.after)
        }
        .frame(width: measures.lead, height: measures.line)
        .accessibilityHidden(true)
    }

    static func spinning(at date: Date) -> Character {
        let frames = Int(date.timeIntervalSinceReferenceDate / frame)
        return Sparks.spin[frames % Sparks.spin.count]
    }

    private var hue: Paint {
        avatar.hue.map(Paint.init) ?? .muted
    }

    private func center(_ character: Character) -> some View {
        cell(character, Typeface.spark(measures.leadSize), hue, share: 26)
    }

    private func side(_ side: Avatar.Side) -> some View {
        let (size, bold, paint): (CGFloat, Bool, Paint) =
            switch side {
            case .empty, .dot: (0.75, false, hue)
            case .queued: (0.42, false, .muted)
            case .interrupted: (0.32, false, .bad)
            }
        let font = Typeface.spark(measures.leadSize * size, bold: bold)
        return cell(side.shown, font, paint, share: 11)
    }

    /// A cell keeps its width whatever is in it, so names line up.
    private func cell(
        _ character: Character, _ font: Font, _ paint: Paint, share: CGFloat
    ) -> some View {
        Text(verbatim: String(character))
            .font(font)
            .foregroundStyle(paint)
            .fixedSize()
            .frame(width: measures.lead * share / 48, height: measures.line)
    }
}

extension Text {
    /// A bot's spark before its name in a line of Subheadline: 1.4 times
    /// the text, as Menlo draws it small in its cell.
    static func spark(_ look: Look?, _ measures: Measures) -> Text {
        let spark = Text(verbatim: String(look?.center ?? "·"))
            .font(Typeface.spark(measures.subSize * 1.4))
            .foregroundStyle(look.map { Paint($0.hue) } ?? .muted)
        return Text("\(spark) ")
    }
}
