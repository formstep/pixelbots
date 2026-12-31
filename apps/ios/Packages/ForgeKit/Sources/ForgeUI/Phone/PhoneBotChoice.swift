import ForgeText
import ForgeWire
import SwiftUI

struct PhoneBotChoice: View {
    let bot: BotInfo
    let seen: Seen
    let selected: String?
    let choose: () -> Void

    @Environment(\.measures) private var measures

    private var standing: Standing? {
        if seen.store.waitingAsks.contains(where: {
            AskPage($0, seen.store.place(of: $0), seen.store.leader, seen.moment).bot == bot.id
        }) { return .asksYou }
        return bot.state
    }

    var body: some View {
        Button(action: choose) {
            VStack(spacing: Space.xs) {
                FaceView(
                    look: seen.looks[bot.id], pixel: Phone.headFace / CGFloat(Pixels.width),
                    works: seen.store.works(bot), isAwake: true, isSquare: false)
                    // Recede only the face. Names and marks remain readable.
                    .opacity(selected == nil || selected == bot.id ? 1 : Fixed.off)
                Text(verbatim: inALine(bot.id))
                    .type(.footnote)
                    .foregroundStyle(selected == bot.id ? Paint.text : Paint.muted)
                    .fixedSize()
                ZStack {
                    Color.clear
                    if let state = standing, let mark = state.mark {
                        Symbol(mark).drawn(beside: .caption, measures)
                            .foregroundStyle(Paint(markOf: state))
                            .livingMarks(state == .working)
                    }
                }
                .frame(height: CGFloat(PixelMark.field.high))
            }
            .padding(.horizontal, Space.xs)
            .frame(minWidth: Phone.botChoice)
            .frame(height: Phone.botChoiceHeight)
            .background(selected == bot.id ? AnyShapeStyle(Paint.raised) : AnyShapeStyle(.clear), in: .rect(cornerRadius: Corner.bubble))
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(verbatim: [inALine(bot.id), standing?.word].compactMap(\.self).joined(separator: ", ")))
        .accessibilityAddTraits(selected == bot.id ? .isSelected : [])
        .accessibilityHint(selected == bot.id ? Text("Show all bots") : Text("Show this bot's work"))
    }
}
