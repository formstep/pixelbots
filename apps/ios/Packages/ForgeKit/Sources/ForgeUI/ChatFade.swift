import SwiftUI

/// Ends the message viewport before the separate To newest slot.
struct ChatFade: View {
    @Environment(\.accessibilityReduceTransparency) private var isSolid

    var body: some View {
        Rectangle()
            .fill(Paint.canvas)
            .mask {
                if isSolid { Color.black }
                else { LinearGradient(colors: [.clear, .black], startPoint: .top, endPoint: .bottom) }
            }
            .frame(height: Space.xxl)
            .allowsHitTesting(false)
            .accessibilityHidden(true)
    }
}
