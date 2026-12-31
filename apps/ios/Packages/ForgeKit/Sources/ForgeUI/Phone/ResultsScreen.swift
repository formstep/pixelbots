import ForgeStore
import ForgeText
import ForgeWire
import ImageIO
import SwiftUI

/// What the bots finished, each as its bot shows it, the last first: what's
/// different now in a sentence, how it was and how it is to slide between,
/// and what its bot tried (docs/spec-ios.md §5.9). The Mac app's page, made
/// for a phone.
struct ResultsScreen: View {
    let session: Session
    let store: FactoryStore

    var body: some View {
        let results = store.shelf.results
        Page(
            session, store, .results, needs: store.readsResults ? [.bots, .results] : [.bots],
            problems: [store.readsResults ? results.problem : nil, store.bots.problem],
            isRead: !store.readsResults || results.value != nil, hasLead: false, hasPrompt: false
        ) { _ in
        } content: { seen in
            if !store.readsResults {
                EmptyLine("Results need a newer Forge on your Mac. Until then they're in the Mac app.")
            } else if let results = results.value {
                if results.isEmpty {
                    EmptyLine(
                        "When a bot finishes something you can see, it shows you here how it was and how it is.")
                }
                ForEach(results, id: \.card) { result in
                    ResultView(store: store, result: result, look: seen.looks[result.bot])
                        .padding(.bottom, Space.xxxl)
                }
            }
        }
    }
}

extension FactoryStore {
    /// Whether results can be asked for over the way there is to the Mac.
    var readsResults: Bool { isHere }
}

/// What changed in a sentence, how it looks, and what was tried.
private struct ResultView: View {
    let store: FactoryStore
    let result: ResultInfo
    let look: Look?

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            Opening(
                place: .card(result.card),
                spoken: "\(inALine(result.bot)) shows \(inALine(result.title)). \(inALine(result.words))"
            ) {
                VStack(alignment: .leading, spacing: Space.s) {
                    HStack(alignment: .firstTextBaseline, spacing: Space.s) {
                        InlineFace(look: look, face: .subheadline)
                        Text(verbatim: "\(inALine(result.bot)) shows \(inALine(result.title))")
                            .type(.subheadline)
                            .foregroundStyle(Paint.muted)
                            .multilineTextAlignment(.leading)
                    }
                    Text(verbatim: inALine(result.words))
                        .type(.title2)
                        .foregroundStyle(Paint.text)
                        .multilineTextAlignment(.leading)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .contentShape(.rect)
            }
            if result.tainted {
                WarningLine(
                    words: "Written after reading something from outside. Check it before you rely on it.")
            }
            if result.has(.after) { ResultPictures(store: store, result: result) }
            if !result.tried.isEmpty { Tried(bot: inALine(result.bot), tried: result.tried) }
        }
        .padding(.top, Space.s)
    }
}

/// The pictures of a result, asked for once it comes into view.
private struct ResultPictures: View {
    let store: FactoryStore
    let result: ResultInfo

    @State private var before: CGImage?
    @State private var after: CGImage?

    /// Asked for again once there's a way to the Mac, and for a newer one.
    private struct Wanted: Hashable {
        let result: ResultInfo
        let isConnected: Bool
    }

    /// The room a picture has until it's there, as wide as high.
    private static let shape: CGFloat = 16 / 10

    var body: some View {
        Group {
            if let problem = data(.after)?.problem ?? data(.before)?.problem {
                EmptyLine("\(problem)")
            } else if let after, let before {
                Slid(before: before, after: after)
            } else if let after, !result.has(.before) {
                Picture(image: after)
                    .clipShape(.rect(cornerRadius: Corner.picture))
                    .accessibilityLabel(Text("How it is now"))
            } else if isUnreadable {
                EmptyLine("The picture can't be shown.")
            } else {
                RoundedRectangle(cornerRadius: Corner.picture)
                    .fill(Paint.panel)
                    .aspectRatio(Self.shape, contentMode: .fit)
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

    private static func picture(_ its: PictureData) -> CGImage? {
        guard let source = CGImageSourceCreateWithData(its.data as CFData, nil) else { return nil }
        return CGImageSourceCreateImageAtIndex(source, 0, nil)
    }
}

/// A picture as wide as its room.
private struct Picture: View {
    let image: CGImage

    var body: some View {
        Image(decorative: image, scale: 1)
            .resizable()
            .aspectRatio(CGFloat(image.width) / CGFloat(max(1, image.height)), contentMode: .fit)
    }
}

/// How it was and how it is in one frame: the newer one from the line to the
/// trailing edge, the older one before it. You slide the line.
private struct Slid: View {
    let before: CGImage
    let after: CGImage

    /// How much of the frame, from its leading edge, shows how it was.
    @State private var share: CGFloat = 0.5
    @State private var wide: CGFloat = 0

    private static let handle: CGFloat = 28

    var body: some View {
        Picture(image: after)
            .overlay(alignment: .leading) {
                Picture(image: before)
                    .frame(width: wide, alignment: .leading)
                    .frame(width: wide * share, alignment: .leading)
                    .clipped()
            }
            .overlay(alignment: .top) { names }
            .clipShape(.rect(cornerRadius: Corner.picture))
            .overlay(alignment: .leading) { line.offset(x: wide * share - Self.handle / 2) }
            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { wide = $0 }
            .contentShape(.rect)
            .gesture(
                DragGesture(minimumDistance: 4).onChanged { drag in
                    guard wide > 0 else { return }
                    share = min(1, max(0, drag.location.x / wide))
                }
            )
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(Text("How it was and how it is"))
            .accessibilityValue(Text(verbatim: "\(Int(share * 100)) percent shows how it was"))
            .accessibilityAdjustableAction { direction in
                share = min(1, max(0, share + (direction == .increment ? 0.25 : -0.25)))
            }
    }

    private var names: some View {
        HStack {
            Tag(name: "Before").opacity(share > 0.2 ? 1 : 0)
            Spacer(minLength: 0)
            Tag(name: "After").opacity(share < 0.8 ? 1 : 0)
        }
        .padding(Space.s)
        .animation(Motion.fade, value: share > 0.2)
        .animation(Motion.fade, value: share < 0.8)
    }

    /// The line between the two, with a handle on it.
    private var line: some View {
        Rectangle()
            .fill(Paint.onStage)
            .frame(width: Phone.line)
            .frame(maxHeight: .infinity)
            .overlay {
                Circle()
                    .fill(Paint.onStage)
                    .frame(width: Self.handle, height: Self.handle)
                    .overlay {
                        HStack(spacing: Space.xs / 2) {
                            Symbol.back.drawn(Space.m)
                            Symbol.opens.drawn(Space.m)
                        }
                        .foregroundStyle(Paint.stage)
                    }
                    .shadow(color: .black.opacity(0.35), radius: 4, y: 1)
            }
            .frame(width: Self.handle)
            .allowsHitTesting(false)
    }
}

/// `Before`, `After`: on the picture, at its corner.
private struct Tag: View {
    let name: LocalizedStringKey

    var body: some View {
        Text(name)
            .type(.caption)
            .foregroundStyle(Paint.onStage)
            .padding(.horizontal, Space.s)
            .padding(.vertical, Space.xs)
            .background(Paint.stage.opacity(0.6), in: .capsule)
    }
}

/// What the bot did in the finished product itself, as you would, and
/// whether each worked.
private struct Tried: View {
    let bot: String
    let tried: [TriedInfo]

    @Environment(\.measures) private var measures

    var body: some View {
        VStack(alignment: .leading, spacing: Space.s) {
            Text(verbatim: "Tried by \(bot)")
                .type(.headline)
                .foregroundStyle(Paint.text)
                .accessibilityAddTraits(.isHeader)
            Text(verbatim: Self.sum(tried))
                .type(.subheadline)
                .foregroundStyle(Paint.muted)
            ForEach(tried.indices, id: \.self) { row(tried[$0]) }
        }
    }

    /// `It says it used what it built, as you would, and all 3 worked.` It's
    /// the bot's word: Forge checked none of it.
    nonisolated static func sum(_ tried: [TriedInfo]) -> String {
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
