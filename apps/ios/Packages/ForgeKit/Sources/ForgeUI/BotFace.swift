import ForgeText
import SwiftUI

// A bot's face says who, and it blinks and looks around while its bot works.
// Words beside it say the same, so VoiceOver passes over it.

/// The pixels as one shape, each a whole number of points: the Bots tab.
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
    var works = false
    /// Whether it stands for the bot itself, and blinks now and then.
    var isAwake = false
    /// The Mac app's rows are built around a square one.
    var isSquare: Bool?

    @Environment(\.isDesk) private var isDesk

    var body: some View {
        if let look {
            CreatureView(
                look: look, width: CGFloat(Pixels.width) * pixel,
                life: works ? .working : isAwake ? .awake : .still, isTrimmed: !(isSquare ?? isDesk))
        } else {
            let high = CGFloat(Pixels.height) * pixel
            Symbol.noBot.drawn(high)
                // A line as high as the words' around it would move it off
                // the middle.
                .lineHeight(nil)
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
    var works = false

    @Environment(\.measures) private var measures

    var body: some View {
        FaceView(look: look, pixel: measures.pixel(beside: face), works: works, isSquare: false)
            .alignmentGuide(.firstTextBaseline) { [size = measures.scale(face).size] in
                $0[.bottom] - Fixed.faceDrop($0.height, beside: size)
            }
    }
}

extension Text {
    /// A bot's face in running text.
    @MainActor
    static func face(
        _ look: Look?, _ measures: Measures, in face: Typeface, does moment: Creature.Moment = .still
    ) -> Text {
        guard let look else {
            return Symbol.noBot.drawn(beside: face, measures).foregroundStyle(Paint.muted)
        }
        let pixel = CreatureView.pixel(across: CGFloat(Pixels.width) * measures.pixel(beside: face))
        let side = CGFloat(Creature.side) * pixel
        let high = side - 2 * pixel
        let image = Image(size: CGSize(width: side, height: high)) { context in
            context.translateBy(x: 0, y: -pixel)
            look.draw(moment, in: context, pixel: pixel)
        }
        return Text(image).baselineOffset(-Fixed.faceDrop(high, beside: measures.scale(face).size))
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
    /// Its row's second line, which says whether its bot works.
    var beside: SecondLine?

    @Environment(\.leadSize) private var size

    var body: some View {
        switch lead {
        // It stands by both lines of its row, and a symbol by the first.
        case .face(let look):
            FaceView(
                look: look, pixel: size.pixel, works: beside?.saysWorking ?? false,
                isAwake: size == .bots
            )
                .padding(.top, Space.xs)
        case .project: LeadSymbol(symbol: .project)
        case .symbol(let symbol, let paint): LeadSymbol(symbol: symbol, paint: paint)
        case .none: Color.clear.frame(height: 0)
        }
    }
}
