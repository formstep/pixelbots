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
            VStack(spacing: Space.s) {
                FaceView(look: seen.looks[bot.id], pixel: Pixel.list, works: seen.store.works(bot), isAwake: true)
                    .frame(width: Fixed.botLead, height: Fixed.botLead)
                Text(verbatim: inALine(bot.id)).type(.caption).foregroundStyle(Paint.text)
                if let state = standing, let mark = state.mark {
                    Symbol(mark).drawn(beside: .caption, measures)
                        .foregroundStyle(Paint(markOf: state))
                        .livingMarks(state == .working)
                }
            }
            .padding(.vertical, Space.s)
            .padding(.horizontal, Space.xs)
            .frame(minWidth: Space.tap, minHeight: Space.tap)
            .background(selected == bot.id ? AnyShapeStyle(Paint.raised) : AnyShapeStyle(.clear), in: .rect(cornerRadius: Corner.bubble))
            .opacity(selected == nil || selected == bot.id ? 1 : Fixed.off)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(verbatim: [inALine(bot.id), standing?.word].compactMap(\.self).joined(separator: ", ")))
        .accessibilityAddTraits(selected == bot.id ? .isSelected : [])
        .accessibilityHint(selected == bot.id ? Text("Show all bots") : Text("Show this bot's work"))
    }
}
