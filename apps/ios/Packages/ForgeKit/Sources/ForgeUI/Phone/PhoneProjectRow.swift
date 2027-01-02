import ForgeText
import ForgeWire
import SwiftUI

/// No standing sentence is sent yet. Instructions aren't progress.
struct PhoneProjectRow: View {
    let project: ProjectInfo
    let seen: Seen

    private var standing: Standing? {
        if project.waits { return .asksYou }
        let cards = seen.store[board: project.name].value?.cards ?? []
        if cards.contains(where: { $0.standing == .known(.failed) }) {
            return cards.first { $0.standing == .known(.failed) }?.state
        }
        return cards.first { $0.standing == .known(.working) }?.state
    }

    var body: some View {
        let name = inALine(project.name)
        let time = seen.moment.brief(project.lastAtMs)
        Opening(
            place: .project(project.name),
            spoken: [name, standing?.word, time].compactMap(\.self).joined(separator: ", ")
        ) {
            PhoneProjectLine(symbol: .projects, paint: Paint(Hue.standing(for: project.name)), name: name) {
                if let standing, let mark = standing.mark {
                    Symbol(mark).drawn(Space.l)
                        .foregroundStyle(Paint(markOf: standing))
                        .livingMarks(standing == .working)
                }
                Text(verbatim: time).type(.subheadline).foregroundStyle(Paint.muted)
            }
        }
    }
}

/// A line of the projects: a symbol, a name, and what stands at its end.
struct PhoneProjectLine<End: View>: View {
    let symbol: Symbol
    let paint: Paint
    let name: String
    var isQuiet = false
    var detail: String?
    var isNew = false
    @ViewBuilder let end: End

    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        let line = size.isAccessibilitySize
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: Space.xs))
            : AnyLayout(HStackLayout(alignment: .firstTextBaseline, spacing: Space.s))
        HStack(spacing: Space.l) {
            symbol.drawn(Space.xl).foregroundStyle(paint)
                .frame(width: Space.xl)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: Space.xs) {
                line {
                    Text(verbatim: name).type(.body).foregroundStyle(isQuiet ? Paint.muted : .text)
                        .lineLimit(size.isAccessibilitySize ? nil : Fixed.projectNameLines)
                        .frame(maxWidth: .infinity, alignment: .leading)
                    HStack(spacing: Space.m) { end }
                        .fixedSize(horizontal: !size.isAccessibilitySize, vertical: true)
                }
                if detail != nil || isNew {
                    HStack(spacing: Space.s) {
                        if let detail {
                            Text(verbatim: held(detail)).type(.subheadline).foregroundStyle(Paint.muted)
                                .lineLimit(size.isAccessibilitySize ? nil : Fixed.projectDetailLines)
                        }
                        Spacer(minLength: 0)
                        if isNew { Unread() }
                    }
                }
            }
        }
        .multilineTextAlignment(.leading)
        .frame(minHeight: Phone.projectRow)
        .contentShape(.rect)
    }
}

extension Hue {
    /// A project has no color of its own yet: its name decides one, always
    /// the same, on any device.
    static func standing(for name: String) -> Hue {
        let sum = name.unicodeScalars.reduce(UInt32(5381)) { $0 &* 33 &+ $1.value }
        return allCases[Int(sum % UInt32(allCases.count))]
    }
}
