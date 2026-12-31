#if os(macOS)
import AppKit
import ForgeText
import SwiftUI

/// What the bots finished, each with its proof.
struct DeskResults: View {
    let results: [Proof]
    let looks: Looks

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: Space.xxxl) {
                ForEach(results) { ProofView(proof: $0, look: looks[$0.bot]) }
            }
            .padding(Space.margin)
        }
        .onDesk("Results", wide: Desk.results)
    }
}

/// What changed in a sentence, how it looks, and what was tried.
struct ProofView: View {
    let proof: Proof
    let look: Look?

    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            HStack(alignment: .bottom, spacing: Space.l) {
                VStack(alignment: .leading, spacing: Space.xs) {
                    HStack(spacing: Space.s) {
                        FaceView(look: look, pixel: Pixel.name)
                        Text(verbatim: "\(inALine(proof.bot)) finished \(inALine(proof.title))")
                            .type(.subheadline)
                            .foregroundStyle(Paint.muted)
                    }
                    Text(verbatim: proof.words)
                        .type(.title2)
                        .foregroundStyle(Paint.text)
                }
                Spacer(minLength: 0)
                Button { whereabouts.push(.card(proof.id)) } label: {
                    HStack(spacing: Space.xs) {
                        Text("Open card")
                        Image(systemName: "chevron.right").imageScale(.small)
                    }
                    .type(.subheadline)
                    .foregroundStyle(Paint.text)
                    .padding(.horizontal, Space.m)
                    .frame(height: Desk.button)
                    .background(Paint.raised, in: .capsule)
                }
                .buttonStyle(.plain)
                .lighterWhenOver()
            }
            if let after = NSImage(contentsOf: proof.after) {
                if let before = proof.before.flatMap(NSImage.init(contentsOf:)) {
                    Compared(before: before, after: after)
                } else {
                    Single(picture: after)
                }
            } else {
                EmptyLine("The picture isn't there any more.")
            }
            if !proof.checks.isEmpty {
                Tried(bot: inALine(proof.bot), checks: proof.checks)
            }
        }
    }
}

/// What the bot did in the finished product itself, as you would, and
/// whether each worked.
private struct Tried: View {
    let bot: String
    let checks: [Proof.Check]

    @Environment(\.measures) private var measures

    var body: some View {
        VStack(alignment: .leading, spacing: Space.m) {
            VStack(alignment: .leading, spacing: Space.xs) {
                Text(verbatim: "Tried by \(bot)")
                    .type(.headline)
                    .foregroundStyle(Paint.text)
                    .accessibilityAddTraits(.isHeader)
                Text(verbatim: sum)
                    .type(.subheadline)
                    .foregroundStyle(Paint.muted)
            }
            LazyVGrid(
                columns: [GridItem(.adaptive(minimum: Desk.check), spacing: Space.m, alignment: .top)],
                alignment: .leading, spacing: Space.m
            ) {
                ForEach(checks, id: \.self) { row($0) }
            }
        }
        .padding(.top, Space.m)
    }

    /// `It used what it built, step by step, as you would. All 3 worked.`
    private var sum: String {
        let failed = checks.count { !$0.isGood }
        let came =
            switch (failed, checks.count) {
            case (0, 1): "It worked."
            case (0, let all): "All \(all) worked."
            case (let some, let all): "\(some) of \(all) didn't work."
            }
        return "It used what it built, step by step, as you would. \(came)"
    }

    private func row(_ check: Proof.Check) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: Space.s) {
            (check.isGood ? Symbol.done : .failed)
                .drawn(beside: .subheadline, measures)
                .foregroundStyle(check.isGood ? Paint.good : .failed)
                .accessibilityLabel(Text(check.isGood ? "worked" : "didn't work"))
            Text(verbatim: check.words)
                .type(.subheadline)
                .foregroundStyle(Paint.text)
            Spacer(minLength: 0)
        }
        .accessibilityElement(children: .combine)
    }
}

/// Before and after: beside each other, or with a line you move between
/// them. A click on either fills the window with it.
private struct Compared: View {
    let before: NSImage
    let after: NSImage

    private enum Way: LocalizedStringKey, CaseIterable {
        case both = "Side by side"
        case slide = "Slide"
    }

    @State private var way = Way.both
    @Environment(\.enlarge) private var enlarge

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            Picker("Show", selection: $way) {
                ForEach(Way.allCases, id: \.self) { Text($0.rawValue).tag($0) }
            }
            .pickerStyle(.segmented)
            .labelsHidden()
            .fixedSize()
            switch way {
            case .both:
                HStack(alignment: .top, spacing: Space.l) {
                    named("Before", before, isBefore: true)
                    named("After", after, isBefore: false)
                }
            case .slide:
                Slid(before: before, after: after)
            }
        }
        .animation(Motion.fade, value: way)
    }

    private func named(
        _ name: LocalizedStringKey, _ picture: NSImage, isBefore: Bool
    ) -> some View {
        VStack(alignment: .leading, spacing: Space.s) {
            Text(name)
                .type(.subheadlineSemibold)
                .foregroundStyle(Paint.text)
                .accessibilityHidden(true)
            Button {
                enlarge(Enlarged(before: before, after: after, isBefore: isBefore))
            } label: {
                Framed(picture: picture)
            }
            .buttonStyle(.plain)
            .hovered(Corner.box + Space.xs, wider: Space.xs)
            .pointerStyle(.zoomIn)
            .accessibilityLabel(Text(name))
            .accessibilityHint(Text("Fills the window"))
        }
    }
}

/// The picture of something that wasn't there before.
private struct Single: View {
    let picture: NSImage

    @Environment(\.enlarge) private var enlarge

    var body: some View {
        Button { enlarge(Enlarged(before: nil, after: picture, isBefore: false)) } label: {
            Framed(picture: picture)
        }
        .buttonStyle(.plain)
        .pointerStyle(.zoomIn)
        .accessibilityLabel(Text("How it looks"))
        .accessibilityHint(Text("Fills the window"))
    }
}

/// A picture as wide as it may be, with an edge, since it can be as dark as
/// the page.
private struct Framed: View {
    let picture: NSImage

    var body: some View {
        Image(nsImage: picture)
            .resizable()
            .scaledToFit()
            .clipShape(.rect(cornerRadius: Corner.box))
            .overlay {
                RoundedRectangle(cornerRadius: Corner.box)
                    .strokeBorder(Paint.fieldEdge, lineWidth: Space.hair)
            }
    }
}

/// How it was on the left of a line and how it is on its right.
private struct Slid: View {
    let before: NSImage
    let after: NSImage

    /// How much of the width shows how it was.
    @State private var share = 0.5
    @State private var wide: CGFloat = 0

    private static let step = 0.1

    var body: some View {
        VStack(spacing: Space.s) {
            HStack {
                Text("Before")
                Spacer()
                Text("After")
            }
            .type(.subheadlineSemibold)
            .foregroundStyle(Paint.text)
            Framed(picture: after)
                .overlay {
                    Framed(picture: before)
                        .mask(alignment: .leading) { Rectangle().scale(x: share, anchor: .leading) }
                }
                .overlay(alignment: .leading) { line }
                .contentShape(.rect)
                .gesture(
                    DragGesture(minimumDistance: 0).onChanged { drag in
                        share = min(1, max(0, drag.location.x / max(wide, 1)))
                    })
                .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { wide = $0 }
        }
        .accessibilityElement()
        .accessibilityLabel(Text("Before and after"))
        .accessibilityValue(Text(share, format: .percent.precision(.fractionLength(0))))
        .accessibilityAdjustableAction { way in
            share = min(1, max(0, share + (way == .increment ? Self.step : -Self.step)))
        }
    }

    /// Dark in a light edge, so it shows on any picture.
    private var line: some View {
        Rectangle()
            .fill(Paint.onAccent)
            .frame(width: Desk.divide)
            .padding(.horizontal, Space.hair)
            .background(Paint.accentFill)
            .overlay {
                Image(systemName: "arrow.left.and.right")
                    .fontWeight(.semibold)
                    .foregroundStyle(Paint.onAccent)
                    .frame(width: Desk.knob, height: Desk.knob)
                    .background(Paint.accentFill, in: .circle)
                    .shadow(radius: Desk.divide)
                    .fixedSize()
            }
            .offset(x: wide * share - Desk.divide / 2 - Space.hair)
            .pointerStyle(.columnResize)
    }
}
#endif
