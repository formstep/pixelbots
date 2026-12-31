#if os(macOS)
import AppKit
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// What the bots finished, each as its bot shows it: the last first.
struct DeskResults: View {
    let store: FactoryStore

    @State private var way = Way.both

    var body: some View {
        let results = store.shelf.results
        ScrollView {
            LazyVStack(alignment: .leading, spacing: Space.xxxl) {
                DeskLoaded(results) { store.retry([.results]) } content: { results in
                    if results.isEmpty {
                        EmptyLine("When a bot finishes something you can see, it shows you here how it was and how it is.")
                    }
                    ForEach(results, id: \.card) { ResultView(store: store, result: $0) }
                }
            }
            .padding(.horizontal, Space.l)
            .padding(.bottom, Space.xxl)
        }
        .environment(\.way, way)
        .onDesk("Results", wide: Desk.results) {
            // Once for all of them.
            if results.value?.contains(where: { $0.has(.before) && $0.has(.after) }) == true {
                WayPicker(way: $way)
            }
        }
        .modifier(KeptUp(store: store, needs: [.bots, .results]))
    }
}

/// What changed in a sentence, how it looks, and what was tried.
private struct ResultView: View {
    let store: FactoryStore
    let result: ResultInfo

    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            HStack(alignment: .bottom, spacing: Space.l) {
                VStack(alignment: .leading, spacing: Space.xs) {
                    HStack(spacing: Space.s) {
                        FaceView(look: store.looks[result.bot], pixel: Pixel.name)
                        Text(verbatim: "\(inALine(result.bot)) shows \(inALine(result.title))")
                            .type(.subheadline)
                            .foregroundStyle(Paint.muted)
                    }
                    Text(verbatim: inALine(result.words))
                        .type(.title2)
                        .foregroundStyle(Paint.text)
                }
                Spacer(minLength: 0)
                Button("Open card") { whereabouts.push(.card(result.card)) }
                    .buttonStyle(AnswerStyle())
                    .help(Text(verbatim: "#\(result.card)"))
            }
            ResultShown(store: store, result: result)
        }
    }
}

/// The pictures of a result, and what was tried.
private struct ResultShown: View {
    let store: FactoryStore
    let result: ResultInfo

    var body: some View {
        if result.tainted { DeskOutside() }
        if result.has(.after) { ResultPictures(store: store, result: result) }
        if !result.tried.isEmpty {
            Tried(bot: inALine(result.bot), tried: result.tried)
        }
    }
}

/// What a card's work came to, where you're asked whether it's done. All of
/// it is its bot's word, and it says so.
struct DeskAskedResult: View {
    let store: FactoryStore
    let done: Ask.Done
    /// The run after which you're asked.
    let run: Int?

    var body: some View {
        let result = store.shelf.results.value?.first { $0.card == done.card }
        VStack(alignment: .leading, spacing: Space.l) {
            if let result {
                VStack(alignment: .leading, spacing: Space.xs) {
                    Text(verbatim: "What \(inALine(result.bot)) shows you")
                        .type(.subheadline)
                        .foregroundStyle(Paint.muted)
                        .accessibilityAddTraits(.isHeader)
                    Text(verbatim: inALine(result.words))
                        .type(.headline)
                        .foregroundStyle(Paint.text)
                    if isOlder(result) {
                        Text("\(inALine(result.bot)) worked on it again since.")
                            .type(.footnote)
                            .foregroundStyle(Paint.muted)
                    }
                }
                ResultShown(store: store, result: result)
            }
        }
        .task(id: store.isConnected) { store.want(.results) }
    }

    /// Whether its bot was at the card once more and showed nothing new.
    /// Another's run after it is most often a review.
    private func isOlder(_ result: ResultInfo) -> Bool {
        done.said?.bot == result.bot && run.map { result.run < $0 } == true
    }
}

/// The pictures of a result, asked for once it comes into view.
private struct ResultPictures: View {
    let store: FactoryStore
    let result: ResultInfo

    @State private var before: NSImage?
    @State private var after: NSImage?

    /// Asked for again once there's a way to the Mac, and for a newer one.
    private struct Wanted: Hashable {
        let result: ResultInfo
        let isConnected: Bool
    }

    var body: some View {
        Group {
            if let problem = data(.after)?.problem ?? data(.before)?.problem {
                EmptyLine("\(problem)")
            } else if let after, let before {
                Compared(before: before, after: after)
            } else if let after, !result.has(.before) {
                Single(picture: after)
            } else if isUnreadable {
                EmptyLine("The picture can't be shown.")
            } else {
                RoundedRectangle(cornerRadius: Corner.box)
                    .fill(Paint.raised)
                    .aspectRatio(Desk.picture, contentMode: .fit)
                    .frame(maxWidth: Desk.picture * Desk.pictureHigh)
                    .accessibilityLabel(Text("The picture is on its way"))
            }
        }
        .task(id: Wanted(result: result, isConnected: store.isConnected)) {
            for side in PictureSide.allCases where result.has(side) {
                store.want(.picture(ofCard: result.card, side))
            }
        }
        .onChange(of: data(.before)?.value, initial: true) { _, its in before = its.flatMap(Self.picture) }
        .onChange(of: data(.after)?.value, initial: true) { _, its in after = its.flatMap(Self.picture) }
    }

    /// Nothing for a side it doesn't have: what's there is of one it replaced.
    private func data(_ side: PictureSide) -> Loaded<PictureData>? {
        guard result.has(side) else { return nil }
        return store.shelf[picture: ResultPictureParams(factory: store.id, card: result.card, side: side)]
    }

    private var isUnreadable: Bool {
        data(.after)?.value != nil && after == nil
            || result.has(.before) && data(.before)?.value != nil && before == nil
    }

    private static func picture(_ its: PictureData) -> NSImage? { NSImage(data: its.data) }
}

/// What the bot did in the finished product itself, as you would, and
/// whether each worked.
private struct Tried: View {
    let bot: String
    let tried: [TriedInfo]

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
                ForEach(tried.indices, id: \.self) { row(tried[$0]) }
            }
        }
        .padding(.top, Space.m)
    }

    /// `It says it used what it built, as you would, and all 3 worked.` It's
    /// the bot's word: Forge checked none of it.
    private var sum: String {
        let failed = tried.count { !$0.worked }
        let came =
            switch (failed, tried.count) {
            case (0, 1): "it worked"
            case (0, 2): "both worked"
            case (0, let all): "all \(all) worked"
            case (let some, let all): "\(some) of \(all) didn't work"
            }
        return "It says it used what it built, as you would, and \(came)."
    }

    private func row(_ one: TriedInfo) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: Space.s) {
            (one.worked ? Symbol.done : .failed)
                .drawn(beside: .subheadline, measures)
                .foregroundStyle(one.worked ? Paint.good : .failed)
                .accessibilityLabel(Text(one.worked ? "worked" : "didn't work"))
            Text(verbatim: inALine(one.words))
                .type(.subheadline)
                .foregroundStyle(Paint.text)
            Spacer(minLength: 0)
        }
        .accessibilityElement(children: .combine)
    }
}

/// How before and after stand to each other.
private enum Way: LocalizedStringKey, CaseIterable {
    case both = "Side by side"
    case slide = "Slide"
}

extension EnvironmentValues {
    /// None where each result has a choice of its own.
    @Entry fileprivate var way: Way?
}

private struct WayPicker: View {
    @Binding var way: Way

    var body: some View {
        Picker("Show", selection: $way) {
            ForEach(Way.allCases, id: \.self) { Text($0.rawValue).tag($0) }
        }
        .pickerStyle(.segmented)
        .labelsHidden()
        .fixedSize()
    }
}

/// Before and after: beside each other, or with a line you move between
/// them. A click on either fills the window with it.
private struct Compared: View {
    let before: NSImage
    let after: NSImage

    @State private var own = Way.both
    @Environment(\.way) private var its
    @Environment(\.enlarge) private var enlarge
    @Environment(\.accessibilityReduceMotion) private var isStill

    var body: some View {
        let way = its ?? own
        VStack(alignment: .leading, spacing: Space.l) {
            if its == nil { WayPicker(way: $own) }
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
        .animation(isStill ? nil : Motion.fade, value: way)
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
                enlarge.does(Enlarged(before: before, after: after, isBefore: isBefore))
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
        Button { enlarge.does(Enlarged(before: nil, after: picture, isBefore: false)) } label: {
            Framed(picture: picture)
        }
        .buttonStyle(.plain)
        .hovered(Corner.box + Space.xs, wider: Space.xs)
        .pointerStyle(.zoomIn)
        .accessibilityLabel(Text("How it looks"))
        .accessibilityHint(Text("Fills the window"))
    }
}

/// A picture as large as there's room for, and never so high that a result
/// doesn't fit in the window: a click shows it large. It has an edge, since it
/// can be as dark as the page.
private struct Framed: View {
    let picture: NSImage

    var body: some View {
        Image(nsImage: picture)
            .resizable()
            .scaledToFit()
            .frame(maxWidth: picture.widest)
            .clipShape(.rect(cornerRadius: Corner.box))
            .overlay {
                RoundedRectangle(cornerRadius: Corner.box)
                    .strokeBorder(Paint.fieldEdge, lineWidth: Space.hair)
            }
    }
}

extension NSImage {
    /// How wide it may be: no higher than a result's pictures are, and no
    /// larger than it is.
    fileprivate var widest: CGFloat {
        size.height > 0 ? min(size.width, size.width / size.height * Desk.pictureHigh) : 0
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
        .frame(maxWidth: after.widest)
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
