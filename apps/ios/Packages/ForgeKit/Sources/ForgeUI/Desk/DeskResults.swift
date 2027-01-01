#if os(macOS)
import AppKit
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// What the bots finished, each as its bot shows it: the last first.
struct DeskResults: View {
    let session: Session
    let store: FactoryStore
    let project: String

    @Environment(\.deskDestination) private var destination
    @Environment(Whereabouts.self) private var whereabouts

    @State private var pages = ProjectResultPages()

    var body: some View {
        let results = store.shelf[results: project, before: nil]
        ScrollView {
            LazyVStack(alignment: .leading, spacing: Space.xxxl) {
                DeskLoaded(results) { store.retry(pages.needs(project)) } content: { _ in
                    let done = Set((store[board: project].value?.cards ?? []).filter { $0.isDone && !$0.waitsForYou }.map(\.number))
                    let finished = pages.results(project, in: store).filter { done.contains($0.card) }
                    if finished.isEmpty {
                        EmptyLine("When a bot finishes something you can see, it shows you here how it was and how it is.")
                    }
                    ForEach(finished, id: \.card) { ResultView(store: store, result: $0, moment: session.moment) }
                    ForEach(Array(pages.cursors.dropFirst().enumerated()), id: \.offset) { _, cursor in
                        if let problem = store.shelf[results: project, before: cursor].problem {
                            FailureLine(words: flowing(problem)) { store.retry([.projectResults(project, before: cursor)]) }
                        }
                    }
                    if let next = pages.next(project, in: store) {
                        Button("Show more") { pages.more(next) }
                            .buttonStyle(AnswerStyle(isQuiet: true))
                            .disabled(!store.isConnected)
                    }
                }
            }
            .padding(.horizontal, Space.margin)
            .padding(.top, Space.xxl)
            .padding(.bottom, Space.xxl)
        }
        .onDesk("", wide: Desk.results, saysName: false) {
            if whereabouts.open[whereabouts.tab]?.isEmpty ?? true {
                HStack {
                    Button { destination.does(.project(project)) } label: {
                        Label { Text(verbatim: inALine(project)) } icon: { Symbol.back.drawn(Desk.icon) }
                    }
                    .buttonStyle(AnswerStyle(isQuiet: true))
                    Spacer()
                }
            }
        }
        .modifier(KeptUp(store: store, needs: pages.needs(project).union([.board(project: project)])))
    }
}

/// What changed in a sentence, how it looks, and what was tried.
private struct ResultView: View {
    let store: FactoryStore
    let result: ResultInfo
    let moment: Moment

    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            Button { whereabouts.push(.card(result.card)) } label: {
                VStack(alignment: .leading, spacing: Space.xs) {
                    Text(verbatim: inALine(result.words)).type(.title2).foregroundStyle(Paint.text)
                    Text(verbatim: moment.heading(result.atMs)).type(.footnote).foregroundStyle(Paint.muted)
                }
                .multilineTextAlignment(.leading)
                .frame(maxWidth: .infinity, alignment: .leading)
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .hovered()
            if result.tainted { DeskOutside() }
            if result.has(.after) { DeskResultPictures(store: store, result: result) }
        }
    }
}

/// The pictures of a result, and what was tried.
private struct ResultShown: View {
    let store: FactoryStore
    let result: ResultInfo

    var body: some View {
        if result.tainted { DeskOutside() }
        if result.has(.after) { DeskResultPictures(store: store, result: result) }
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
struct DeskResultPictures: View {
    let store: FactoryStore
    let result: ResultInfo
    var pictureWidth: CGFloat = Desk.resultPicture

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
                Compared(before: before, after: after, pictureWidth: pictureWidth)
            } else if let after, !result.has(.before) {
                Single(picture: after, pictureWidth: pictureWidth)
            } else if isUnreadable {
                EmptyLine("The picture can't be shown.")
            } else {
                RoundedRectangle(cornerRadius: Corner.box)
                    .fill(Paint.raised)
                    .aspectRatio(Desk.picture, contentMode: .fit)
                    .frame(maxWidth: pictureWidth)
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

/// Before and after, beside each other. A click on either fills the window
/// with it.
private struct Compared: View {
    let before: NSImage
    let after: NSImage
    let pictureWidth: CGFloat

    @Environment(\.enlarge) private var enlarge

    var body: some View {
        HStack(alignment: .top, spacing: Space.l) {
            named("Before", before, isBefore: true)
            named("After", after, isBefore: false)
        }
    }

    private func named(
        _ name: LocalizedStringKey, _ picture: NSImage, isBefore: Bool
    ) -> some View {
        VStack(alignment: .leading, spacing: Space.s) {
            Text(name)
                .type(.footnote)
                .foregroundStyle(Paint.muted)
                .accessibilityHidden(true)
            Button {
                enlarge.does(Enlarged(before: before, after: after, isBefore: isBefore))
            } label: {
                Framed(picture: picture, pictureWidth: pictureWidth)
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
    let pictureWidth: CGFloat

    @Environment(\.enlarge) private var enlarge

    var body: some View {
        Button { enlarge.does(Enlarged(before: nil, after: picture, isBefore: false)) } label: {
            Framed(picture: picture, pictureWidth: pictureWidth)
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
    let pictureWidth: CGFloat

    var body: some View {
        Image(nsImage: picture)
            .resizable()
            .scaledToFit()
            .frame(maxWidth: min(pictureWidth, picture.widest))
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
#endif
