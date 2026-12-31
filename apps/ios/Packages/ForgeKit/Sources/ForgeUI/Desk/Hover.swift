import SwiftUI

extension View {
    /// Shows on the Mac that the pointer is over something that can be
    /// clicked: a ground a little wider than it, so nothing moves. A phone has
    /// no pointer, and its screens stay as they are.
    func hovered(_ corner: CGFloat = Corner.box, wider: CGFloat = Desk.halo) -> some View {
        modifier(Hovered(corner: corner, wider: wider))
    }

    /// The same for what has a ground of its own, which gets lighter.
    func lighterWhenOver() -> some View { modifier(LighterWhenOver()) }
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

private struct LighterWhenOver: ViewModifier {
    @Environment(\.isDesk) private var isDesk
    @Environment(\.isEnabled) private var isEnabled
    @State private var isOver = false

    func body(content: Content) -> some View {
        if isDesk {
            content
                .brightness(isOver && isEnabled ? Desk.over : 0)
                .animation(Desk.quick, value: isOver)
                .onHover { isOver = $0 }
        } else {
            content
        }
    }
}

/// A row of the Mac app's sidebar or of a list. The chosen one has the
/// brightest ground and its tile is the accent's, the one under the pointer
/// is a little lighter. It's drawn here since the system's own ground of a chosen row is as blue as its icon.
struct DeskRowStyle: ButtonStyle {
    var isChosen = false

    @State private var isOver = false

    func makeBody(configuration: Configuration) -> some View {
        let shape = RoundedRectangle(cornerRadius: Desk.rowCorner)
        configuration.label
            .environment(\.isDeskChosen, isChosen)
            .padding(.horizontal, Desk.rowIn)
            .padding(.vertical, Space.xs)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background {
                if isChosen {
                    shape.fill(Paint.text).opacity(Desk.chosen)
                } else {
                    shape.fill(Paint.text)
                        .opacity(isOver || configuration.isPressed ? Desk.over : 0)
                }
            }
            .contentShape(.rect(cornerRadius: Desk.rowCorner))
            .animation(Desk.quick, value: isOver)
            .onHover { isOver = $0 }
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
}
