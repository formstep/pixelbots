import ForgeText
import SwiftUI

// A bot's face: its pixels in its hue. It says who; what the bot does is
// said in words beside it, so the face stands still, and VoiceOver passes
// over it.

/// The pixels as one shape, each a whole number of points.
struct FacePixels: Shape {
    let pixels: Pixels
    let pixel: CGFloat

    func path(in rect: CGRect) -> Path {
        Path { path in
            for (y, row) in pixels.rows.enumerated() {
                for (x, isDrawn) in row.enumerated() where isDrawn {
                    path.addRect(
                        CGRect(
                            x: rect.minX + CGFloat(x) * pixel, y: rect.minY + CGFloat(y) * pixel,
                            width: pixel, height: pixel))
                }
            }
        }
    }

    func sizeThatFits(_ proposal: ProposedViewSize) -> CGSize {
        CGSize(
            width: CGFloat(Pixels.width) * pixel, height: CGFloat(Pixels.height) * pixel)
    }
}

struct FaceView: View {
    /// None for a bot the factory no longer has.
    let look: Look?
    let pixel: CGFloat

    var body: some View {
        if let look {
            FacePixels(pixels: look.pixels, pixel: pixel)
                .fill(Paint(look.hue))
                .fixedSize()
                .accessibilityHidden(true)
        } else {
            let high = CGFloat(Pixels.height) * pixel
            Symbol.noBot.drawn(high)
                .foregroundStyle(Paint.muted)
                .fixedSize()
                .frame(width: CGFloat(Pixels.width) * pixel, height: high)
                .accessibilityHidden(true)
        }
    }
}

/// A face beside the name of its bot, on the line of its words.
struct InlineFace: View {
    let look: Look?
    let face: Typeface

    @Environment(\.measures) private var measures

    var body: some View {
        FaceView(look: look, pixel: measures.pixel(beside: face))
            .alignmentGuide(.firstTextBaseline) { [size = measures.scale(face).size] in
                $0[.bottom] - size * Fixed.faceDrop
            }
    }
}

extension Text {
    /// A bot's face in running text.
    @MainActor
    static func face(_ look: Look?, _ measures: Measures, in face: Typeface) -> Text {
        guard let look else {
            return Symbol.noBot.drawn(beside: face, measures).foregroundStyle(Paint.muted)
        }
        let shape = FacePixels(pixels: look.pixels, pixel: measures.pixel(beside: face))
        let size = shape.sizeThatFits(.unspecified)
        let image = Image(size: size) { context in
            context.fill(shape.path(in: CGRect(origin: .zero, size: size)), with: .foreground)
        }
        .renderingMode(.template)
        return Text(image)
            .baselineOffset(-measures.scale(face).size * Fixed.faceDrop)
            .foregroundStyle(Paint(look.hue))
    }
}

/// What the faces of a list measure, and the column they stand in.
enum LeadSize {
    case rows
    /// The list of bots.
    case bots

    var width: CGFloat { self == .rows ? Space.lead : Fixed.botLead }
    var pixel: CGFloat { self == .rows ? Pixel.row : Pixel.list }
}

extension EnvironmentValues {
    @Entry var leadSize = LeadSize.rows
}

/// What stands before a row's text.
enum Lead: Hashable {
    case face(Look)
    case project
    case symbol(Symbol, Paint)
    /// A line without a bot, as a workflow's. Its place stays empty.
    case none

    /// A bot's face, or for one the factory no longer has a dashed ring.
    init(_ look: Look?) {
        self = look.map(Lead.face) ?? .symbol(.noBot, .muted)
    }
}

struct LeadView: View {
    let lead: Lead

    @Environment(\.leadSize) private var size

    var body: some View {
        switch lead {
        // It stands by both lines of its row, and a symbol by the first.
        case .face(let look): FaceView(look: look, pixel: size.pixel).padding(.top, Space.xs)
        case .project: LeadSymbol(symbol: .project)
        case .symbol(let symbol, let paint): LeadSymbol(symbol: symbol, paint: paint)
        case .none: Color.clear.frame(height: 0)
        }
    }
}
