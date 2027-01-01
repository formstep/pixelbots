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
            ZStack { pages }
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
        }
        .foregroundStyle(Paint.onStage)
        .background(Paint.stage)
        .preferredColorScheme(.dark)
        .simultaneousGesture(DragGesture().onEnded { drag in
            if drag.translation.height > Space.tap && drag.translation.height > abs(drag.translation.width) { close() }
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
