import SwiftUI

/// The letter of the app's icon, a P that is a bot, a pixel at a time: its
/// body, and the cursor beside its foot. Its eyes are left open.
/// `App/AppIcon.icon` has the same shape.
struct AppLetter: View {
    let pixel: CGFloat

    private static let rows = [
        ".##########.", "############", "############", "##..####..##", "##..####..##", "############",
        "############", "###########.", "####........", "####...cccc.", "####...cccc.", "####...cccc.",
    ]

    var body: some View {
        Canvas { canvas, _ in
            for (sign, paint) in [("#" as Character, Paint.accentFill), ("c", .good)] {
                canvas.fill(shape(of: sign), with: .style(paint), style: FillStyle(antialiased: false))
            }
        }
        .frame(width: pixel * CGFloat(Self.rows.count), height: pixel * CGFloat(Self.rows.count))
    }

    private func shape(of sign: Character) -> Path {
        Path { path in
            for (y, row) in Self.rows.enumerated() {
                for (x, its) in row.enumerated() where its == sign {
                    path.addRect(
                        CGRect(x: CGFloat(x) * pixel, y: CGFloat(y) * pixel, width: pixel, height: pixel))
                }
            }
        }
    }
}

/// The app's mark, where a screen has nothing else. The launch screen's
/// picture (`LaunchMark` in the iPhone app's assets) is this one.
struct AppMark: View {
    var body: some View {
        let shape = RoundedRectangle(cornerRadius: Fixed.markCorner)
        AppLetter(pixel: Fixed.markPixel)
            .frame(width: Fixed.mark, height: Fixed.mark)
            .background(Paint.panel, in: shape)
            .overlay { shape.strokeBorder(Paint.fieldEdge, lineWidth: Space.hair) }
            .accessibilityElement()
            .accessibilityLabel("Pixelbots")
            .accessibilityAddTraits(.isImage)
    }
}
