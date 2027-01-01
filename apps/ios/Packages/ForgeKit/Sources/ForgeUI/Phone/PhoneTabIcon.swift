import ForgeText
import SwiftUI

/// Bots is three pixel faces in a stack: a list of bots, and none of the
/// factory's own.
struct PhoneTabIcon: View {
    let tab: Tabs
    let isChosen: Bool

    var body: some View {
        if tab == .bots {
            FaceStack().accessibilityHidden(true)
        } else {
            tab.symbol(isChosen: isChosen).drawn(Fixed.tabSymbol)
        }
    }
}

private struct FaceStack: View {
    @Environment(\.displayScale) private var scale

    var body: some View {
        // Whole pixels of the screen, so that three so small stay sharp.
        let pixel = max(1, (Phone.stackFace / CGFloat(Pixels.width) * scale).rounded()) / scale
        VStack(spacing: pixel) {
            face(.cat, pixel)
            HStack(spacing: 2 * pixel) {
                face(.dome, pixel)
                face(.bear, pixel)
            }
        }
    }

    private func face(_ shape: FaceShape, _ pixel: CGFloat) -> some View {
        FacePixels(pixels: shape.pixels, pixel: pixel).fill(style: FillStyle(antialiased: false)).fixedSize()
    }
}
