import SwiftUI

extension View {
    /// Shows on the Mac that the pointer is over something that can be
    /// clicked: a ground a little wider than it, so nothing moves, and a little
    /// taller, which rows that touch each other aren't. A phone has no
    /// pointer, and its screens stay as they are.
    func hovered(
        _ corner: CGFloat = Desk.rowCorner, wider: CGFloat = Desk.halo, taller: CGFloat = Space.xs
    ) -> some View {
        modifier(Hovered(corner: corner, wider: wider, taller: taller))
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
    /// Its whole shape takes a click, and the keyboard's ring goes around it.
    /// A phone has no such ring.
    func clickable(in shape: some Shape) -> some View {
        #if os(macOS)
            contentShape([.interaction, .focusEffect], shape)
        #else
            contentShape(.interaction, shape)
        #endif
    }

    /// Keeps whether the pointer is over it.
    func pointed(_ isOver: Binding<Bool>) -> some View { modifier(Pointed(isOver: isOver)) }
}

private struct Pointed: ViewModifier {
    @Binding var isOver: Bool

    @Environment(\.isAllPointedAt) private var isAll

    func body(content: Content) -> some View {
        content.onHover { isOver = $0 }.onAppear { if isAll { isOver = true } }
    }
}

private struct Hovered: ViewModifier {
    let corner: CGFloat
    let wider: CGFloat
    let taller: CGFloat

    @Environment(\.isDesk) private var isDesk
    @Environment(\.isEnabled) private var isEnabled
    @State private var isOver = false

    func body(content: Content) -> some View {
        if isDesk {
            content
                .background {
                    RoundedRectangle(cornerRadius: corner)
                        .fill(Paint.text)
                        .opacity(isOver && isEnabled ? Desk.over : 0)
                        .padding(.horizontal, -wider)
                        .padding(.vertical, -taller)
                        .animation(Desk.quick, value: isOver)
                }
                .pointed($isOver)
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
                .pointed($isOver)
        } else {
            content
        }
    }
}

extension View {
    /// A scroll view that cuts nothing off a ground that hangs out of its
    /// words: it's wider by as much at both sides, and its words stay put.
    func roomForGrounds() -> some View {
        contentMargins(.horizontal, Desk.halo, for: .scrollContent)
            .padding(.horizontal, -Desk.halo)
    }
}

/// A row of the Mac app's sidebar or of a list. The chosen one has the
/// brightest ground and its tile is the accent's, the one under the pointer
/// is a little lighter. It's drawn here since the system's own ground of a
/// chosen row is as blue as its icon.
struct DeskRowStyle: ButtonStyle {
    /// Leave room above the title and below the last chip, even when it wraps.
    static let result = DeskRowStyle(hangs: true, verticalInset: Space.s)

    var isChosen = false
    /// Whether its ground hangs out at both sides, so that on a page its words
    /// stand at the same edge as all others.
    var hangs = false

    var verticalInset = Space.xs

    func makeBody(configuration: Configuration) -> some View {
        DeskRowGround(isChosen: isChosen, hangs: hangs, isPressed: configuration.isPressed, verticalInset: verticalInset) {
            configuration.label
        }
    }
}

/// One selection and hover background even if a row contains two actions.
struct DeskRowGround<Label: View>: View {
    let isChosen: Bool
    var hangs = false
    var isPressed = false
    var verticalInset = Space.xs
    @ViewBuilder let label: Label

    @Environment(\.isEnabled) private var isEnabled
    @State private var isOver = false

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: Desk.rowCorner)
        let ground =
            if isChosen || isPressed { Desk.chosen } else if isOver && isEnabled { Desk.over } else {
                0.0
            }
        label
            .environment(\.isDeskChosen, isChosen)
            .padding(.horizontal, Desk.halo)
            .padding(.vertical, verticalInset)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background { shape.fill(Paint.text).opacity(ground) }
            .clickable(in: shape)
            .animation(Desk.quick, value: ground)
            .pointed($isOver)
            .padding(.horizontal, hangs ? -Desk.halo : 0)
    }
}

/// A button of the Mac app: the first is the accent's, the others are gray.
struct AnswerStyle: ButtonStyle {
    var isFirst = false
    /// Only its words, until the pointer is over them.
    var isQuiet = false
    /// Whether its words end at the edge that the controls over and under it
    /// end at: the ground they get hangs out.
    var hangs = false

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
            .pointed($isOver)
            .padding(.trailing, hangs ? -Space.m : 0)
    }
}

extension EnvironmentValues {
    @Entry var isDeskChosen = false
    /// For a picture: as if the pointer were over everything at once.
    @Entry var isAllPointedAt = false
    /// Whether the button this is the label of is held down.
    @Entry var isPressed = false
}
