import SwiftUI

struct PhoneSection: View {
    let name: LocalizedStringKey
    var all: Int?
    var open: (() -> Void)?

    var body: some View {
        HStack(alignment: .firstTextBaseline) {
            Text(name).type(.subheadline).foregroundStyle(Paint.muted)
                .accessibilityAddTraits(.isHeader)
            Spacer(minLength: Space.s)
            if let all, let open {
                Button(action: open) {
                    HStack(spacing: Space.xs) {
                        Text("All \(all)").type(.subheadline)
                        Symbol.opens.drawn(Space.m)
                    }
                    .foregroundStyle(Paint.muted)
                    .frame(minHeight: Space.tap)
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
            }
        }
        .padding(.top, Space.xxl)
        .padding(.bottom, Space.s)
    }
}
