import ForgeText
import SwiftUI

/// The lead stands over its one conversation. The native toolbar keeps the
/// menu; this measured head belongs to the chat's pinned chrome.
struct PhoneLeadHead: View {
    let who: ChatWho

    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        Button {
            if let bot = who.bot { whereabouts.push(.bot(bot)) }
        } label: {
            VStack(spacing: Space.s) {
                FaceView(
                    look: who.looks.first ?? nil,
                    pixel: Phone.headFace / CGFloat(Pixels.width), works: who.works,
                    isAwake: true, isSquare: false)
                Text(verbatim: who.name).type(.footnote)
                    .foregroundStyle(Paint.text)
                    .padding(.horizontal, Space.m).padding(.vertical, Space.xs)
                    .modifier(PromptGround(corner: Corner.bubble))
            }
            .frame(minWidth: Space.tap, minHeight: Space.tap)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(verbatim: "\(who.name), opens its page"))
        .accessibilityAddTraits(.isHeader)
    }
}
