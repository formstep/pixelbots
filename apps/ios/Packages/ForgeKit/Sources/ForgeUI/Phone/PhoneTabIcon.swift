import ForgeText
import SwiftUI

/// Bots is the plain pixel face Onur chose, never a factory bot or a dot.
struct PhoneTabIcon: View {
    let tab: Tabs
    let isChosen: Bool

    var body: some View {
        if tab == .bots {
            FacePixels(pixels: FaceShape.cat.pixels, pixel: Fixed.tabSymbol / CGFloat(Pixels.width))
                .frame(width: Fixed.tabSymbol, height: Fixed.tabSymbol)
                .accessibilityHidden(true)
        } else {
            tab.symbol(isChosen: isChosen).drawn(Fixed.tabSymbol)
        }
    }
}
