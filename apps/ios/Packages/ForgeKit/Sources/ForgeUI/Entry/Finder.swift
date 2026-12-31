import SwiftUI

/// The square the camera looks through (`.finder`). Without a camera it's
/// black, and has no marks.
struct Finder: View {
    let camera: Camera
    let isLooking: Bool
    let seen: ([String]) -> Void
    let failed: () -> Void

    private static let corners: [Alignment] = [.topLeading, .topTrailing, .bottomTrailing, .bottomLeading]

    var body: some View {
        ZStack {
            Rectangle().fill(Paint.stage)
            if camera == .on { CameraView(isLooking: isLooking, seen: seen, failed: failed) }
            if camera.hasPicture {
                ForEach(Self.corners.indices, id: \.self) { corner in
                    FinderMark()
                        .stroke(Paint.onStage, lineWidth: Fixed.finderLine)
                        .frame(width: Fixed.finderMark, height: Fixed.finderMark)
                        .rotationEffect(.degrees(90 * Double(corner)))
                        .frame(
                            maxWidth: .infinity, maxHeight: .infinity,
                            alignment: Self.corners[corner])
                }
                .padding(Fixed.finderInset)
            }
        }
        .frame(width: Fixed.finder, height: Fixed.finder)
        .clipShape(.rect(cornerRadius: Corner.picture))
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(camera.hasPicture ? "Camera" : "No camera")
        .accessibilityAddTraits(.isImage)
    }
}

/// The top leading one of the four, its line inside its square.
private struct FinderMark: Shape {
    func path(in rect: CGRect) -> Path {
        let square = rect.insetBy(dx: Fixed.finderLine / 2, dy: Fixed.finderLine / 2)
        var path = Path()
        path.move(to: CGPoint(x: square.minX, y: rect.maxY))
        path.addArc(
            tangent1End: CGPoint(x: square.minX, y: square.minY),
            tangent2End: CGPoint(x: rect.maxX, y: square.minY),
            radius: Corner.picture - Fixed.finderLine / 2)
        path.addLine(to: CGPoint(x: rect.maxX, y: square.minY))
        return path
    }
}
