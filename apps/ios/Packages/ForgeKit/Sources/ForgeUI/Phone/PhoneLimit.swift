import ForgeStore
import ForgeText
import SwiftUI

/// Reading the providers belongs to this sheet. An unrelated full limit
/// should never look like a stop sign on every tab.
struct PhoneUsageSheet: View {
    let session: Session
    let store: FactoryStore
    let tab: Tabs

    var body: some View {
        NavigationStack {
            UsedScreen(session: session, store: store, tab: tab, isSheet: true)
                .environment(\.hasTabs, false)
                .navigationTitle("Usage & limits")
                .toolbarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) { CloseButton() }
                }
        }
    }
}

struct PhoneLimits: View {
    let part: LimitsPart

    var body: some View {
        VStack(spacing: Space.l) {
            ForEach(Array(part.lines.enumerated()), id: \.offset) { _, line in
                VStack(alignment: .leading, spacing: Space.s) {
                    ViewThatFits(in: .horizontal) {
                        HStack(alignment: .firstTextBaseline) { heading(line) }
                        VStack(alignment: .leading, spacing: Space.xs) { heading(line) }
                    }
                    if let percent = line.percent {
                        ProgressView(value: Double(min(100, max(0, percent))), total: 100)
                            .tint(line.standing == nil ? Paint.accentFill : .failed)
                            .accessibilityHidden(true)
                    }
                    if let detail = detail(line) {
                        Text(verbatim: detail).type(.footnote).foregroundStyle(Paint.muted)
                    }
                }
                .accessibilityElement(children: .combine)
            }
        }
        .padding(Space.l)
        .background(Paint.panel, in: .rect(cornerRadius: Corner.field))
        .padding(.vertical, Space.m)
    }

    @ViewBuilder private func heading(_ line: LimitsPart.Line) -> some View {
        let name = part.provider == "Claude" && line.name == "session"
            ? "5-hour session" : line.name.prefix(1).uppercased() + line.name.dropFirst()
        Text(verbatim: name).type(.subheadlineSemibold).foregroundStyle(Paint.text)
        if let percent = line.percent {
            Text(verbatim: "\(percent)% used")
                .type(.subheadlineSemibold)
                .foregroundStyle(line.standing == nil ? Paint.text : .failed)
                .frame(maxWidth: .infinity, alignment: .trailing)
        }
    }

    private func detail(_ line: LimitsPart.Line) -> String? {
        let parts = [line.standing?.word, line.resets].compactMap { $0 }
        guard !parts.isEmpty else { return nil }
        let text = parts.joined(separator: " · ")
        return text.prefix(1).uppercased() + text.dropFirst()
    }
}
