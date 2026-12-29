import SwiftUI

/// The clear, reserved lane. Fading a positional button never collapses it;
/// recovery remains usable even when there is no room to read a message.
struct PreviousLane: View {
    let state: PreviousMessage.State
    let showsButton: Bool
    let isReadable: Bool
    let canFind: Bool
    let isAway: Bool
    let find: () -> Void

    @Environment(\.measures) private var measures

    var body: some View {
        VStack(spacing: Space.s) {
            switch state {
            case .failed(let words):
                FailureLine(words: words, retryLabel: "Try finding your previous message again", retry: find)
            case .none:
                note("No earlier message of yours here.")
            case .more(let count):
                Text("None in \(count.formatted(.number.locale(Forges.english))) older messages.")
                    .type(.footnote)
                    .foregroundStyle(Paint.muted)
                    .fixedSize(horizontal: false, vertical: true)
                jump("Look further back", label: "Look further back for a message you wrote")
                    .disabled(!canFind)
            case .idle, .looking:
                jump(state == .looking ? "Looking…" : "Previous message", label: "To your previous message")
                    .opacity(isReadable && showsButton ? 1 : 0)
                    .allowsHitTesting(isReadable && showsButton)
                    .accessibilityHidden(!isReadable || !showsButton)
                    .disabled(state == .looking || !canFind)
            }
        }
        .frame(maxWidth: .infinity, minHeight: Space.tap)
        .padding(.bottom, Space.m)
    }

    private func note(_ words: LocalizedStringKey) -> some View {
        Text(words)
            .type(.footnote)
            .foregroundStyle(Paint.muted)
            .fixedSize(horizontal: false, vertical: true)
    }

    private func jump(_ words: LocalizedStringKey, label: LocalizedStringKey) -> some View {
        Button(action: find) {
            HStack(spacing: Space.s) {
                if state == .looking {
                    ProgressView().controlSize(.small)
                        .frame(width: Space.xl, height: Space.xl)
                        .accessibilityHidden(true)
                } else {
                    Symbol.previous.drawn(Space.xl).accessibilityHidden(true)
                }
                Text(words)
                    .type(.subheadlineSemibold)
                    .fixedSize(horizontal: false, vertical: true)
                    .multilineTextAlignment(.center)
            }
            .foregroundStyle(Paint.text)
            .padding(.horizontal, Space.l)
            .padding(.vertical, Space.m)
            .frame(minWidth: Space.tap, minHeight: Space.tap)
            .background(Paint.raised, in: .capsule)
            .contentShape(.capsule)
        }
        .buttonStyle(AsDrawn())
        .accessibilityLabel(label)
        .accessibilityHint(isAway && !canFind ? "Connect to look further back" : "Shows the earlier message you wrote")
    }
}
