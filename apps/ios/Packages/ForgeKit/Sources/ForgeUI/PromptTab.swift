import SwiftUI

/// The solid tab belongs to its control. Its lower edge is open at the join.
struct PromptTab: ViewModifier {
    @Environment(\.colorScheme) private var scheme
    @Environment(\.outlineWidth) private var width
    var joined = true

    func body(content: Content) -> some View {
        let corner = joined ? Corner.box : Space.tap / 2
        let shape = UnevenRoundedRectangle(
            topLeadingRadius: corner, bottomLeadingRadius: joined ? 0 : corner,
            bottomTrailingRadius: joined ? 0 : corner, topTrailingRadius: corner)
        content
            .padding(.horizontal, Space.m)
            .padding(.vertical, Space.xs)
            .frame(minHeight: joined ? Space.xxxl : Space.tap)
            .background(Paint.panel, in: shape)
            .overlay {
                shape.hairline(scheme == .dark ? .edge : .fieldEdge)
                    .mask { Rectangle().padding(.bottom, joined ? width : 0) }
            }
    }
}
