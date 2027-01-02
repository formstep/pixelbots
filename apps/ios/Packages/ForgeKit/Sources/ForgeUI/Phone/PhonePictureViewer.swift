import ForgeStore
import ForgeWire
import SwiftUI

/// The system's paging over the black stage. It leaves its source page,
/// including any question and draft, untouched behind the presentation.
struct PhonePictureViewer: View {
    let store: FactoryStore
    let result: PhonePictureSubject
    let close: () -> Void

    @State private var side: PictureSide
    @State private var scale: CGFloat = 1
    @GestureState private var magnification: CGFloat = 1
    @State private var offset = CGSize.zero
    @GestureState private var translation = CGSize.zero

    private var isZoomed: Bool { scale > 1 || magnification > 1 }
    @Environment(\.accessibilityReduceMotion) private var isStill

    init(store: FactoryStore, result: ResultInfo, initial: PictureSide, close: @escaping () -> Void) {
        self.init(store: store, subject: PhonePictureSubject(result), initial: initial, close: close)
    }

    init(store: FactoryStore, subject: PhonePictureSubject, initial: PictureSide, close: @escaping () -> Void) {
        self.store = store
        self.result = subject
        self.close = close
        _side = State(initialValue: subject.has(initial) ? initial : subject.pictures.first ?? initial)
    }

    private var sides: [PictureSide] { PictureSide.allCases.filter(result.has) }

    var body: some View {
        VStack(spacing: Space.s) {
            HStack {
                Text(side == .before ? "Before" : "After").type(.headline)
                    .accessibilityAddTraits(.isHeader)
                Spacer()
                Button("Close", systemImage: "xmark", action: close)
                    .labelStyle(.iconOnly).frame(minWidth: Space.tap, minHeight: Space.tap)
            }
            .padding(.horizontal, Space.l)
            if let problem = store.shelf[picture: ResultPictureParams(factory: store.id, card: result.card, side: side)].problem {
                Text(verbatim: problem).type(.body).padding(.horizontal, Space.l)
            }
            ZStack {
                if isZoomed { picture(side) } else { pages }
            }
                .scaleEffect(max(1, scale * magnification))
                .offset(x: offset.width + translation.width, y: offset.height + translation.height)
                .clipped()
                .contentShape(.rect)
                .simultaneousGesture(MagnifyGesture()
                    .updating($magnification) { value, scale, _ in scale = value.magnification }
                    .onEnded { value in
                        scale = max(1, scale * value.magnification)
                        if scale == 1 { offset = .zero }
                    })
                .gesture(DragGesture()
                    .updating($translation) { value, translation, _ in
                        if isZoomed { translation = value.translation }
                    }
                    .onEnded { value in
                        if isZoomed {
                            offset.width += value.translation.width
                            offset.height += value.translation.height
                        }
                    }, including: isZoomed ? .all : .none)
                .onTapGesture(count: 2) {
                    scale = isZoomed ? 1 : 2
                    offset = .zero
                }
                .accessibilityRepresentation {
                    Slider(value: Binding(
                        get: { side == .before ? 0 : 1 },
                        set: { side = $0 < 1 ? sides.first ?? side : sides.last ?? side }
                    ), in: 0...1, step: 1) {
                        Text(side == .before ? "Before" : "After")
                    }
                    .accessibilityValue(Text(verbatim: "\((sides.firstIndex(of: side) ?? 0) + 1) of \(sides.count)"))
                    .accessibilityAction(named: Text("Close"), close)
                }
            VStack(alignment: .leading, spacing: Space.xs) {
                if let bot = result.bot {
                    HStack(alignment: .firstTextBaseline, spacing: Space.xs) {
                        Text("Shown by").type(.subheadline)
                        PhoneBotName(bot: bot, looks: store.looks)
                    }
                    .accessibilityElement(children: .combine)
                }
                Text("Pixelbots never asks you to do anything in a picture.").type(.footnote)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, Space.l)
        }
        .task(id: store.isConnected) {
            // Paging/accessibility may keep an image page offscreen. The
            // viewer itself owns loading, including the side selected by VO.
            for side in sides { store.want(.picture(ofCard: result.card, side)) }
        }
        .onChange(of: side) { scale = 1; offset = .zero }
        .foregroundStyle(Paint.onStage)
        .background(Paint.stage)
        .preferredColorScheme(.dark)
        .simultaneousGesture(DragGesture().onEnded { drag in
            if !isZoomed, drag.translation.height > Space.tap && drag.translation.height > abs(drag.translation.width) { close() }
        })
        .accessibilityAction(.escape, close)
    }

    @ViewBuilder private var pages: some View {
        #if os(iOS)
            if isStill {
                picture(side)
                    .gesture(DragGesture().onEnded { drag in
                        guard abs(drag.translation.width) > abs(drag.translation.height), abs(drag.translation.width) > Space.tap else { return }
                        withAnimation(Motion.fade) { side = drag.translation.width < 0 ? sides.last ?? side : sides.first ?? side }
                    })
                    .id(side).transition(.opacity)
            } else {
                TabView(selection: $side) {
                    ForEach(sides, id: \.self) { side in picture(side).tag(side) }
                }
                .tabViewStyle(.page(indexDisplayMode: .never))
            }
        #else
            picture(side)
        #endif
    }

    private func picture(_ side: PictureSide) -> some View {
        PhoneResultImage(store: store, subject: result, side: side)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}
