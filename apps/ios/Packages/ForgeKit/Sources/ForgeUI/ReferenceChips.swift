import ForgeText
import SwiftUI

/// The phone's reference choices, using the bot chips without faces.
struct ReferenceChips: View {
    let offers: Offers
    @Binding var text: String

    var body: some View {
        ScrollView(.horizontal) {
            HStack(spacing: Space.s) {
                ForEach(references, id: \.self) { reference in
                    Button { fill(reference) } label: {
                        Text(verbatim: inALine(reference.written))
                            .type(.subheadline)
                            .foregroundStyle(Paint.text)
                            .padding(.horizontal, Fixed.chipSides)
                            .frame(minHeight: Space.tap)
                    }
                    .buttonStyle(ChipStyle())
                    // As with @, retain the tap while the prompt rises.
                    .highPriorityGesture(TapGesture().onEnded { fill(reference) })
                }
            }
            .padding(.horizontal, Space.l)
        }
        .scrollIndicators(.never)
        .padding(.horizontal, -Space.l)
        .padding(.bottom, Space.m)
    }

    private var references: [Reference] {
        offers.items.compactMap { offer in
            if case .reference(let reference) = offer { reference } else { nil }
        }
    }

    private func fill(_ reference: Reference) {
        text = offers.text(taking: .reference(reference))
    }
}
