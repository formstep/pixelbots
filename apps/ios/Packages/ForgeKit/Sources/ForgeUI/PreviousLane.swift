import SwiftUI

/// The reserved lane. Fading a positional button never collapses it;
/// recovery remains usable even when there is no room to read a message.
/// On a phone the messages pass behind it.
struct PreviousLane: View {
    let state: PreviousMessage.State
    let showsButton: Bool
    let canFind: Bool
    let isAway: Bool
    let find: () -> Void

    @Environment(\.isDesk) private var isDesk

    var body: some View {
        VStack(spacing: Space.s) {
            switch state {
            case .failed(let words):
                FailureLine(words: words, retryLabel: "Try finding your previous message again", retry: find)
                    .pinned()
            case .none:
                note
            case .more:
                note
                jump("Look further back", label: "Look further back for a message you wrote")
                    .disabled(!canFind)
            case .idle, .looking:
                jump(state == .looking ? "Looking…" : "Previous message", label: "To your previous message")
                    .shown(showsButton)
                    .disabled(state == .looking || !canFind)
            }
        }
        .frame(maxWidth: .infinity, minHeight: Space.tap)
        // On a phone it floats close under the bar.
        .padding(.bottom, isDesk ? Space.m : Space.s)
    }

    @ViewBuilder private var note: some View {
        let words = Text(verbatim: state.words ?? "")
            .type(.footnote)
            .foregroundStyle(Paint.muted)
            .fixedSize(horizontal: false, vertical: true)
        if isDesk {
            words
        } else {
            words
                .padding(.horizontal, Space.l)
                .padding(.vertical, Space.s)
                .floating(isPressed: false)
        }
    }

    private func jump(_ words: LocalizedStringKey, label: LocalizedStringKey) -> some View {
        Button(action: find) {
            HStack(spacing: Space.s) {
                if state == .looking {
                    ProgressView().controlSize(.small)
                        .frame(width: Space.xl, height: Space.xl)
                        .accessibilityHidden(true)
                } else {
                    Symbol.previous.drawn(Space.l).accessibilityHidden(true)
                }
                Text(words)
                    .type(.footnote)
                    .fontWeight(.semibold)
                    .fixedSize(horizontal: false, vertical: true)
                    .multilineTextAlignment(.center)
            }
            .foregroundStyle(Paint.text)
            .padding(.horizontal, Space.m)
            .padding(.vertical, Space.xs)
            .frame(minHeight: Fixed.disc)
            .floating()
            .lighterWhenOver()
            .frame(minWidth: Space.tap, minHeight: Space.tap)
            .contentShape(.rect)
        }
        .buttonStyle(FaintWhenOff())
        // The phone scrolls behind this button. At equal priority its
        // full-screen scroll view wins the accessibility hit test.
        .accessibilitySortPriority(isPhone ? -1 : 0)
        .accessibilityLabel(label)
        .accessibilityHint(isAway && !canFind ? "Connect to look further back" : "Shows the earlier message you wrote")
    }
}
