import ForgeText
import SwiftUI

// The iPhone app's own measures (apps/ios/DESIGN.md, The phone's own
// measures). The Mac app has `Desk` for its own.

enum Phone {
    /// The round ground a face stands on in a list of chats.
    static let plate: CGFloat = 52
    /// One face on it. Two side by side or up to four in a square are
    /// smaller, and keep clear of the ground's edge.
    static let plateFace: CGFloat = 32
    static let plateFaces: CGFloat = 16
    static let pageInset: CGFloat = 24
    static let chatInset: CGFloat = 16
    static let dockInset: CGFloat = 12
    static let projectFace: CGFloat = 32
    static let botChoice: CGFloat = 68
    static let botChoiceHeight: CGFloat = 92
    static let workRow: CGFloat = 58
    static let projectRow: CGFloat = 52
    static let workGap: CGFloat = 14
    /// A single result fills the row. Otherwise leave the start of
    /// another card visible, including on a narrow phone.
    static func resultWidth(in width: CGFloat, single: Bool) -> CGFloat {
        let available = max(0, width - 2 * Space.l)
        return single ? available : min(320, available * 0.85)
    }
    static let previewHeight: CGFloat = 160
    static let resultHeight: CGFloat = 119
    static let promptHeight: CGFloat = 52
    /// A face of the three on the Bots tab.
    static let stackFace: CGFloat = 13
    /// A face in the Bots strip.
    static let headFace: CGFloat = 48
    static let headFaces: CGFloat = 24
    /// How much of the screen's text a bot's bubble takes at most.
    static let bubbleShare: CGFloat = 0.86
    /// Between the bubbles of one message.
    static let bubbleGap: CGFloat = 3
    /// The ring of a limit.
    static let ring: CGFloat = 84
    static let ringLine: CGFloat = 5
    /// The line that joins the faces of a day, and the one you slide between
    /// how it was and how it is.
    static let line: CGFloat = 2
    /// How much of the canvas is in the glass of what's pinned under the bar,
    /// and in the prompt's: what passes behind stays to be seen, and what's
    /// written on the glass reads over it.
    static let pinnedTint = 0.6
    /// How much of the canvas lies over what passes the screen's very edge.
    static let edgeShade = 0.9
    /// The same behind the words of a bar, and how far into the shade they stand.
    static let barShade = 0.75
    static let barMiddle = 0.35
    static let promptTint = 0.7
}

/// One face, or the few of a project, on a round ground: who a row of the
/// chats is. The pixels of each are whole ones.
struct Plate: View {
    /// None is a bot the factory no longer has.
    let looks: [Look?]
    var works = false
    /// What stands there without a face.
    var symbol = Symbol.chat

    var body: some View {
        Circle()
            .fill(Paint.panel)
            .frame(width: Phone.plate, height: Phone.plate)
            .overlay { faces }
            .accessibilityHidden(true)
    }

    @ViewBuilder private var faces: some View {
        switch looks.count {
        case 0:
            symbol.drawn(Phone.plate * 0.44).foregroundStyle(Paint.muted)
        case 1:
            face(looks[0], Phone.plateFace, isAwake: true)
        case 2:
            HStack(spacing: Space.xs / 2) { ForEach(0..<2, id: \.self) { face(looks[$0], Phone.plateFaces) } }
        default:
            let shown = Array(looks.prefix(4))
            VStack(spacing: Space.xs / 2) {
                HStack(spacing: Space.xs / 2) {
                    ForEach(0..<min(2, shown.count), id: \.self) { face(shown[$0], Phone.plateFaces) }
                }
                HStack(spacing: Space.xs / 2) {
                    ForEach(2..<shown.count, id: \.self) { face(shown[$0], Phone.plateFaces) }
                }
            }
        }
    }

    private func face(_ look: Look?, _ width: CGFloat, isAwake: Bool = false) -> some View {
        FaceView(
            look: look, pixel: width / CGFloat(Pixels.width), works: works, isAwake: isAwake,
            isSquare: false)
    }
}

/// A row of the chats: who, in semibold, one grey line of what was last said
/// or of what it's doing, and when.
struct ChatsRow<Second: View>: View {
    let place: Place?
    let looks: [Look?]
    var symbol = Symbol.chat
    let name: String
    var works = false
    var time: String?
    var isPinned = false
    var isNew = false
    let spoken: String
    @ViewBuilder let second: Second

    @Environment(\.measures) private var measures

    var body: some View {
        Opening(place: place, spoken: spoken) {
            HStack(spacing: Space.m) {
                Plate(looks: looks, works: works, symbol: symbol)
                VStack(alignment: .leading, spacing: Space.xs / 2) {
                    HStack(alignment: .firstTextBaseline, spacing: Space.s) {
                        Text(verbatim: name)
                            .type(.headline)
                            .foregroundStyle(Paint.text)
                            .lineLimit(1)
                        if isPinned {
                            Symbol.pinned.drawn(beside: .footnote, measures)
                                .foregroundStyle(Paint.muted)
                        }
                        Spacer(minLength: 0)
                        if let time {
                            Text(verbatim: time)
                                .type(.footnote)
                                .foregroundStyle(Paint.muted)
                                .lineLimit(1)
                                .fixedSize()
                        }
                    }
                    HStack(alignment: .firstTextBaseline, spacing: Space.s) {
                        second
                            .type(.subheadline)
                            .foregroundStyle(Paint.muted)
                            .lineLimit(1)
                            .frame(maxWidth: .infinity, alignment: .leading)
                        if isNew { Unread() }
                    }
                }
            }
            .padding(.vertical, Space.s + Space.xs / 2)
            .contentShape(.rect)
        }
    }
}

extension Moment {
    /// When something was, as short as it stays true on a row: the time
    /// today, else the day alone.
    func brief(_ atMs: Int) -> String {
        let (when, clock) = (when(atMs), clock(atMs))
        guard when != clock, when.hasSuffix(" \(clock)") else { return when }
        return String(when.dropLast(clock.count + 1))
    }
}
