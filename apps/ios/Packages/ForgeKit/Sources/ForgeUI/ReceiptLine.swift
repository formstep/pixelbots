import ForgeStore
import SwiftUI

/// A sent message follows the person to pages, never into its conversation.
struct ReceiptLine: View {
    let store: FactoryStore
    var joined = false

    private struct Watch: Equatable {
        let message: String
        let isActive: Bool
    }

    @State private var hasSheet = false

    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.scenePhase) private var phase
    @Environment(\.appearsActive) private var isInFront

    private var isVisible: Bool {
        phase == .active && isInFront && !hasSheet && !store.answerInteraction.isEnlarged
    }

    var body: some View {
        if let receipt = whereabouts.afterSending(in: store) {
            let line = receipt.resolve(runs: store.runs.value ?? [], messages: store.chat(receipt.talk).messages)
            Button {
                receipt.dismiss()
                whereabouts.open(receipt.talk, at: line.message)
            } label: {
                StartsLine(starts: line.starts, looks: store.looks, mark: line.mark, isFromOutside: line.isFromOutside)
                    .modifier(PromptTab(joined: joined))
                    // The clear room is above the tab, never over Talk.
                    .padding(.top, joined ? Space.m : 0)
                    .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityLabel(Text(verbatim: line.starts.words))
            .accessibilityHint("Opens this message in Chat")
            #if os(macOS)
            .background { SheetPresence { hasSheet = $0 } }
            #endif
            .onChange(of: line, initial: true) { _, line in
                if isVisible, receipt.announce(line) { AccessibilityNotification.Announcement(line.starts.words).post() }
            }
            .onChange(of: isVisible) { _, visible in
                if visible, receipt.announce(line) { AccessibilityNotification.Announcement(line.starts.words).post() }
            }
            .task(id: Watch(message: receipt.message.id, isActive: isVisible)) {
                store.want(.runs)
                store.want(.chat(receipt.talk))
                guard isVisible else { return }
                let clock = ContinuousClock()
                while !Task.isCancelled, !receipt.isGone {
                    let start = clock.now
                    do { try await Task.sleep(for: .seconds(1)) } catch { return }
                    guard !Task.isCancelled, isVisible else { return }
                    let now = receipt.resolve(runs: store.runs.value ?? [], messages: store.chat(receipt.talk).messages)
                    receipt.seen(now, for: start.duration(to: clock.now))
                }
            }
        }
    }
}
