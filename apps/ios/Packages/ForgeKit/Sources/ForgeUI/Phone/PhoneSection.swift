import SwiftUI

struct PhoneSection: View {
    let name: LocalizedStringKey
    var all: Int?
    var open: (() -> Void)?

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Space.s) {
            Text(name).type(.subheadlineSemibold).foregroundStyle(Paint.muted)
                .accessibilityAddTraits(.isHeader)
                .padding(.top, Space.l)
                .padding(.bottom, Space.s)
            Spacer(minLength: 0)
            if let all, let open {
                Button(action: open) {
                    HStack(spacing: Space.xs) {
                        Text("All \(all)").type(.subheadline)
                        Symbol.opens.drawn(Space.m)
                    }
                    .foregroundStyle(Paint.muted)
                    // The tap square fits inside the same space as a heading without All.
                    .padding(.top, Space.l)
                    .padding(.bottom, Space.s)
                    .frame(minWidth: Space.tap, minHeight: Space.tap, alignment: .trailing)
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
            }
        }
        .padding(.top, Space.s)
    }
}
