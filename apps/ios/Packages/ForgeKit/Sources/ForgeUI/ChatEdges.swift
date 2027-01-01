import SwiftUI

/// What stands over a chat's messages and at their foot. On a phone the
/// messages run to the screen's edges behind all of it and stay to be seen:
/// the head is a bar of the scroll's own, so only the system's soft blur is
/// on what passes under it, and the way to the newest message floats over
/// them. The Mac app ends them in the canvas at both edges.
struct ChatEdges<Head: View>: ViewModifier {
    let scroll: ChatScroll
    let previous: PreviousMessage
    /// Whether the way to the newest message shows.
    let showsNewest: Bool
    let isReadable: Bool
    /// How high the head is.
    @Binding var head: CGFloat
    let toNewest: () -> Void
    @ViewBuilder let top: Head

    @Environment(\.isDesk) private var isDesk
    @Environment(\.accessibilityReduceMotion) private var isStill

    func body(content: Content) -> some View {
        if isDesk {
            content
                .overlay(alignment: .bottom) { ChatFade() }
                .safeAreaInset(edge: .bottom, spacing: 0) {
                    if showsNewest {
                        NewestButton(act: toNewest)
                            .padding(.vertical, Space.m)
                            .shown(isReadable)
                            .frame(maxWidth: .infinity)
                            .background(Paint.canvas)
                            .transition(.opacity)
                    }
                }
                .animation(isStill ? nil : Motion.fade, value: scroll.isAtEnd)
                .padding(.top, head)
                .overlay(alignment: .top) {
                    ChatTopEdge(scroll: scroll, previous: previous) { top }
                        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { head = $0 }
                }
        } else {
            content
                .overlay(alignment: .bottom) {
                    if showsNewest {
                        NewestButton(act: toNewest)
                            .padding(.bottom, Space.m)
                            .shown(isReadable)
                            .transition(.opacity)
                    }
                }
                .animation(isStill ? nil : Motion.fade, value: scroll.isAtEnd)
                .barred(.top) {
                    top.onGeometryChange(for: CGFloat.self) { $0.size.height } action: { head = $0 }
                }
        }
    }
}

/// What stands over a chat's messages in the Mac app, and how they fade out
/// under it. It reads the fade itself, so that the messages aren't built anew
/// with each step of it.
private struct ChatTopEdge<Content: View>: View {
    let scroll: ChatScroll
    let previous: PreviousMessage
    @ViewBuilder let content: Content

    var body: some View {
        TopEdge(faded: previous.hasLane ? scroll.fadedUnderLane : scroll.faded) { content }
    }
}

/// Back to the newest line.
private struct NewestButton: View {
    let act: () -> Void

    var body: some View {
        Button(action: act) {
            Symbol.newest.drawn(Fixed.discSymbol)
                .foregroundStyle(Paint.text)
                .frame(width: Space.tap, height: Space.tap)
                .contentShape(.circle)
        }
        .buttonStyle(.plain)
        .modifier(NewestGround())
        .lighterWhenOver(in: Circle())
        .accessibilityLabel("To the newest message")
    }
}

/// Glass on a phone, and a solid disc under it in the Mac app.
private struct NewestGround: ViewModifier {
    @Environment(\.isDesk) private var isDesk

    func body(content: Content) -> some View {
        if isDesk {
            content.background(Paint.raised, in: .circle).glassEffect(.regular.interactive(), in: .circle)
        } else {
            content.floating(in: Circle())
        }
    }
}

extension View {
    /// The ground of what floats over a chat's messages: glass on a phone, so
    /// that they pass under it, and the raised ground in the Mac app. The
    /// tests' pictures have that one too, as glass is drawn by the screen.
    func floating(
        in shape: some Shape = Capsule(style: .circular), isPressed: Bool = true
    ) -> some View {
        modifier(Floating(shape: shape, isPressed: isPressed))
    }

    /// What stays under a phone's bar while the screen scrolls, on glass:
    /// messages and rows pass behind it, and it must read over any of them.
    /// The Mac app has the canvas there.
    func pinned() -> some View {
        modifier(Pinned())
    }
}

private struct Floating<Ground: Shape>: ViewModifier {
    let shape: Ground
    /// Whether it answers a finger, as a button does.
    let isPressed: Bool

    @Environment(\.isDesk) private var isDesk
    @Environment(\.colorScheme) private var scheme

    func body(content: Content) -> some View {
        if isPhone, !isDesk {
            content.glassEffect(
                isPressed ? .regular.interactive() : .regular.tint(Paint.canvas.color(scheme).opacity(Phone.pinnedTint)),
                in: shape)
        } else {
            content.background(Paint.raised, in: shape)
        }
    }
}

private struct Pinned: ViewModifier {
    @Environment(\.isDesk) private var isDesk

    func body(content: Content) -> some View {
        if isDesk {
            content
        } else {
            content
                .padding(.horizontal, Space.m)
                .padding(.top, Space.s)
                .floating(
                    in: RoundedRectangle(cornerRadius: Corner.bubble, style: .circular),
                    isPressed: false
                )
                // As wide as the prompt.
                .padding(.horizontal, Space.l - Space.margin)
                .padding(.bottom, Space.s)
        }
    }
}
