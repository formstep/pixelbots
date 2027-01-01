import ForgeText
import SwiftUI

// The marks of a state that the app draws itself: tiles that move while a bot
// works, a broken block for what failed, an empty field for what waits for
// you, and what warns.

extension EnvironmentValues {
    /// For pictures: where the tiles are, instead of one step after the other.
    @Entry var heldStep: Int?
}

extension Text {
    /// A mark in running text, in the color of its words. A pixel is `pixel`
    /// points. Tiles rest in it: `livingMarks` moves them.
    init(_ mark: PixelMark, pixel: CGFloat) {
        let size = CGSize(width: CGFloat(mark.wide) * pixel, height: CGFloat(mark.high) * pixel)
        let image = Image(size: size) { canvas in
            canvas.fill(mark.path(pixel: pixel), with: .color(.black), style: FillStyle(antialiased: false))
        }
        self = Text(image.renderingMode(.template))
            // Read as nothing: the word beside it is.
            .accessibilityLabel(Text(verbatim: ""))
            .customAttribute(DrawnMark(mark: mark, pixel: pixel))
    }
}

extension PixelMark {
    fileprivate func path(at step: Int = 0, pixel: CGFloat) -> Path {
        Path { path in
            for box in boxes(at: step) {
                path.addRect(
                    CGRect(
                        x: CGFloat(box.x) * pixel, y: CGFloat(box.y) * pixel,
                        width: CGFloat(box.wide) * pixel, height: CGFloat(box.high) * pixel))
            }
        }
    }
}

private struct DrawnMark: TextAttribute {
    let mark: PixelMark
    let pixel: CGFloat
}

/// Draws a line's marks from a whole pixel of the screen on: words end
/// anywhere, and a mark after them would lie across two.
private struct MarkRenderer: TextRenderer {
    /// Where the tiles are. None leaves them out: the system draws them.
    let step: Int?

    func draw(layout: Text.Layout, in canvas: inout GraphicsContext) {
        for run in layout.flatMap(\.self) {
            guard let its = run[DrawnMark.self] else {
                canvas.draw(run)
                continue
            }
            if its.mark == .tiles, step == nil { continue }
            let at = run.typographicBounds.rect.origin
            let whole = at.onWholePixels(canvas.environment.displayScale)
            var canvas = canvas
            if its.mark == .tiles, let step, step > 0 {
                canvas.translateBy(x: whole.x, y: whole.y)
                canvas.fill(
                    its.mark.path(at: step, pixel: its.pixel), with: .style(Paint(markOf: .working)),
                    style: FillStyle(antialiased: false))
            } else {
                canvas.translateBy(x: whole.x - at.x, y: whole.y - at.y)
                canvas.draw(run)
            }
        }
    }
}

extension CGPoint {
    fileprivate func onWholePixels(_ scale: CGFloat) -> CGPoint {
        CGPoint(x: (x * scale).rounded() / scale, y: (y * scale).rounded() / scale)
    }
}

/// The tiles in a text move, all on a screen at the same step. They rest with
/// Reduce Motion, while the Mac is away, and in a window that isn't in front.
private struct LivingMarks: ViewModifier {
    /// Whether there are any: they stand only for what's worked on.
    let move: Bool

    @Environment(\.accessibilityReduceMotion) private var isStill
    @Environment(\.isMacAway) private var isAway
    @Environment(\.appearsActive) private var isInFront
    @Environment(\.heldStep) private var held

    func body(content: Content) -> some View {
        let moves = move && !isStill && !isAway && isInFront
        let step = moves ? held : 0
        content
            .textRenderer(MarkRenderer(step: step))
            .overlayPreferenceValue(Text.LayoutKey.self) { texts in
                if step == nil { MovingTiles(texts: texts) }
            }
    }
}

/// The moving tiles, each over its place in the text.
private struct MovingTiles: View {
    let texts: Text.LayoutKey.Value

    @Environment(\.displayScale) private var scale
    @Environment(\.self) private var environment

    var body: some View {
        GeometryReader { room in
            ForEach(Array(places(in: room).enumerated()), id: \.offset) { _, place in
                TilesOnScreen(
                    pixel: place.pixel, scale: scale,
                    color: Paint(markOf: .working).resolve(in: environment).resolve(in: environment).cgColor
                )
                .frame(
                    width: CGFloat(PixelMark.tiles.wide) * place.pixel,
                    height: CGFloat(PixelMark.tiles.high) * place.pixel
                )
                .offset(x: place.at.x, y: place.at.y)
            }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    private func places(in room: GeometryProxy) -> [(at: CGPoint, pixel: CGFloat)] {
        var places: [(at: CGPoint, pixel: CGFloat)] = []
        for text in texts {
            let origin = room[text.origin]
            for run in text.layout.flatMap(\.self) {
                guard let its = run[DrawnMark.self], its.mark == .tiles else { continue }
                let at = run.typographicBounds.rect.origin.onWholePixels(scale)
                places.append((CGPoint(x: origin.x + at.x, y: origin.y + at.y), its.pixel))
            }
        }
        return places
    }
}

/// The system moves them, and the app sleeps: to draw the window anew at each
/// step took a twentieth of a processor's core as long as a bot worked.
final class TilesLayer: CAShapeLayer {
    func show(pixel: CGFloat, scale: CGFloat, color: CGColor) {
        let paths = (0..<PixelMark.steps).map { PixelMark.tiles.path(at: $0, pixel: pixel).cgPath }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        defer { CATransaction.commit() }
        (path, fillColor, contentsScale) = (paths[0], color, scale)
        let moves = CAKeyframeAnimation(keyPath: "path")
        moves.values = Motion.tiles.map { step, _ in paths[step] }
        moves.calculationMode = .discrete
        let round = Motion.tiles.reduce(0) { $0 + $1.1 }
        var at: TimeInterval = 0
        // One time more than there are steps: the last one's end.
        var times: [NSNumber] = [0]
        for (_, time) in Motion.tiles {
            at += time
            times.append(NSNumber(value: at / round))
        }
        moves.keyTimes = times
        moves.duration = round
        moves.repeatCount = .infinity
        moves.preferredFrameRateRange = CAFrameRateRange(minimum: 8, maximum: 30, preferred: 25)
        moves.isRemovedOnCompletion = false
        // All of them began at one time, however late one comes.
        moves.beginTime = (CACurrentMediaTime() / round).rounded(.down) * round
        add(moves, forKey: "moves")
    }
}

#if os(macOS)
private struct TilesOnScreen: NSViewRepresentable {
    let pixel: CGFloat
    let scale: CGFloat
    let color: CGColor

    func makeNSView(context: Context) -> TilesView { TilesView() }

    func updateNSView(_ view: TilesView, context: Context) {
        view.tiles.show(pixel: pixel, scale: scale, color: color)
    }
}

final class TilesView: NSView {
    let tiles = TilesLayer()

    init() {
        super.init(frame: .zero)
        wantsLayer = true
        layer?.addSublayer(tiles)
    }

    required init?(coder: NSCoder) { nil }

    /// From the top down, as the boxes are counted.
    override var isFlipped: Bool { true }
}
#else
private struct TilesOnScreen: UIViewRepresentable {
    let pixel: CGFloat
    let scale: CGFloat
    let color: CGColor

    func makeUIView(context: Context) -> TilesView { TilesView() }

    func updateUIView(_ view: TilesView, context: Context) {
        view.tiles.show(pixel: pixel, scale: scale, color: color)
    }
}

final class TilesView: UIView {
    let tiles = TilesLayer()

    init() {
        super.init(frame: .zero)
        layer.addSublayer(tiles)
    }

    required init?(coder: NSCoder) { nil }
}
#endif

extension View {
    /// For text with marks: they're sharp, and the tiles move while something
    /// is worked on.
    func livingMarks(_ move: Bool) -> some View { modifier(LivingMarks(move: move)) }
}

/// How something stands, where a row or a card has little room: the moving
/// tiles alone while a bot works, and else the mark and its word.
struct StateMark: View {
    let standing: Standing

    @Environment(\.measures) private var measures

    var body: some View {
        let works = standing == .working
        Group {
            if works {
                Symbol.works.drawn(marking: .footnote, measures)
                    .foregroundStyle(Paint(markOf: standing))
                    .help(Text(verbatim: standing.word))
            } else {
                Text.status(standing, measures, in: .footnote)
            }
        }
        .type(.footnote)
        .foregroundStyle(Paint.muted)
        .livingMarks(works)
        .fixedSize()
        .accessibilityElement()
        .accessibilityLabel(Text(verbatim: standing.word))
    }
}
