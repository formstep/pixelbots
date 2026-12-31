import SwiftUI

extension View {
    /// Shows on the Mac that the pointer is over something that can be
    /// clicked: a ground a little wider than it, so nothing moves. A phone has
    /// no pointer, and its screens stay as they are.
    func hovered(_ corner: CGFloat = Desk.rowCorner, wider: CGFloat = Desk.halo) -> some View {
        modifier(Hovered(corner: corner, wider: wider))
    }

    /// The same for what has a ground of its own, in the shape it has: a veil
    /// in the color of what's written on it, so that white, black and gray all
    /// answer. In a button's label it answers a press too.
    func lighterWhenOver(
        _ ink: Paint = .text, in shape: some Shape = Capsule(style: .circular)
    ) -> some View {
        modifier(LighterWhenOver(ink: ink, shape: shape))
    }
}

extension View {
    /// Rows that belong together stand on a panel in the Mac app, where a page
    /// is wide. On the phone they're on the page.
    func deskPanel() -> some View { modifier(DeskPanel()) }
}

private struct DeskPanel: ViewModifier {
    @Environment(\.isDesk) private var isDesk

    func body(content: Content) -> some View {
        if isDesk {
            content
                // Under the pointer a row stays inside of it.
                .environment(\.hoverRoom, EdgeInsets(top: 0, leading: Space.s, bottom: 0, trailing: Space.s))
                .padding(.horizontal, Space.l)
                .padding(.vertical, Space.s)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(Paint.panel, in: .rect(cornerRadius: Corner.box))
                .padding(.vertical, Space.s)
        } else {
            content
        }
    }
}

private struct Hovered: ViewModifier {
    let corner: CGFloat
    let wider: CGFloat

    @Environment(\.isDesk) private var isDesk
    @Environment(\.isEnabled) private var isEnabled
    @Environment(\.hoverRoom) private var room
    @State private var isOver = false

    func body(content: Content) -> some View {
        if isDesk {
            content
                .background {
                    RoundedRectangle(cornerRadius: corner)
                        .fill(Paint.text)
                        .opacity(isOver && isEnabled ? Desk.over : 0)
                        .padding(room.map { $0.negative } ?? EdgeInsets(all: -wider))
                        .animation(Desk.quick, value: isOver)
                }
                .onHover { isOver = $0 }
        } else {
            content
        }
    }
}

private struct LighterWhenOver<Ground: Shape>: ViewModifier {
    let ink: Paint
    let shape: Ground

    @Environment(\.isDesk) private var isDesk
    @Environment(\.isEnabled) private var isEnabled
    @Environment(\.isPressed) private var isPressed
    @State private var isOver = false

    func body(content: Content) -> some View {
        if isDesk {
            let veil = !isEnabled ? 0 : isPressed ? Desk.chosen : isOver ? Desk.over : 0
            content
                .overlay {
                    shape.fill(ink).opacity(veil).allowsHitTesting(false)
                        .animation(Desk.quick, value: veil)
                }
                .onHover { isOver = $0 }
        } else {
            content
        }
    }
}

/// A row of the Mac app's sidebar or of a list. The chosen one has the
/// brightest ground and its tile is the accent's, the one under the pointer
/// is a little lighter. It's drawn here since the system's own ground of a
/// chosen row is as blue as its icon.
struct DeskRowStyle: ButtonStyle {
    var isChosen = false
    /// Whether its ground hangs out at both sides, so that on a page its words
    /// stand at the same edge as all others.
    var hangs = false

    @Environment(\.isEnabled) private var isEnabled
    @State private var isOver = false

    func makeBody(configuration: Configuration) -> some View {
        let shape = RoundedRectangle(cornerRadius: Desk.rowCorner)
        let ground =
            if isChosen || configuration.isPressed { Desk.chosen } else if isOver && isEnabled { Desk.over } else {
                0.0
            }
        configuration.label
            .environment(\.isDeskChosen, isChosen)
            .padding(.horizontal, hangs ? Desk.halo : Desk.rowIn)
            .padding(.vertical, Space.xs)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background { shape.fill(Paint.text).opacity(ground) }
            .clickable(in: shape)
            .animation(Desk.quick, value: ground)
            .onHover { isOver = $0 }
            .padding(.horizontal, hangs ? -Desk.halo : 0)
    }
}

/// A button of the Mac app: the first is the accent's, the others are gray.
struct AnswerStyle: ButtonStyle {
    var isFirst = false
    /// Only its words, until the pointer is over them.
    var isQuiet = false

    @Environment(\.isEnabled) private var isEnabled
    @State private var isOver = false

    func makeBody(configuration: Configuration) -> some View {
        let isLit = isQuiet && isEnabled && (isOver || configuration.isPressed)
        let ink: Paint = isFirst ? .onAccent : isQuiet && !isLit ? .muted : .text
        configuration.label
            .type(.subheadlineSemibold)
            .foregroundStyle(ink)
            .padding(.horizontal, isQuiet ? Space.m : Space.l)
            .frame(minHeight: Desk.answer)
            .background {
                if !isQuiet { Capsule(style: .circular).fill(isFirst ? Paint.accentFill : .raised) }
            }
            .lighterWhenOver(ink)
            .environment(\.isPressed, configuration.isPressed)
            .opacity(isEnabled ? 1 : Fixed.off)
            .clickable(in: .capsule)
            .animation(Desk.quick, value: isLit)
            .onHover { isOver = $0 }
    }
}

extension View {
    /// Its whole shape takes a click, and the keyboard's ring goes around it.
    /// A phone has no such ring.
    fileprivate func clickable(in shape: some Shape) -> some View {
        #if os(macOS)
        contentShape([.interaction, .focusEffect], shape)
        #else
        contentShape(.interaction, shape)
        #endif
    }
}

extension EdgeInsets {
    fileprivate init(all: CGFloat) {
        self.init(top: all, leading: all, bottom: all, trailing: all)
    }

    fileprivate var negative: EdgeInsets {
        EdgeInsets(top: -top, leading: -leading, bottom: -bottom, trailing: -trailing)
    }
}

extension EnvironmentValues {
    /// How much wider than itself a row's ground gets, where there's less
    /// room than usual.
    @Entry fileprivate var hoverRoom: EdgeInsets?
    @Entry var isDeskChosen = false
    /// Whether the button this is the label of is held down.
    @Entry var isPressed = false
}
