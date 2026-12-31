#if os(macOS)
import AppKit
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// The list over the prompt while you type `/` or `@`: what it could become,
/// and what each does. ↑ and ↓ go through it, ⏎ takes one, tab fills it in,
/// and esc puts the list away.
struct DeskOffers: View {
    let offers: Offers
    let store: FactoryStore
    /// Puts it in the prompt.
    let fill: (Offer) -> Void
    /// The same, and does it if nothing's missing.
    let take: (Offer) -> Void
    let close: () -> Void

    @State private var picked = 0

    var body: some View {
        let picked = min(picked, offers.items.count - 1)
        ScrollViewReader { reader in
            ScrollView {
                VStack(alignment: .leading, spacing: Desk.divide) {
                    ForEach(Array(offers.items.enumerated()), id: \.element) { at, offer in
                        Button { take(offer) } label: { DeskOffer(offer: offer, store: store) }
                            .buttonStyle(DeskRowStyle(isChosen: at == picked))
                            .id(at)
                            .accessibilityAddTraits(at == picked ? .isSelected : [])
                    }
                }
                .padding(Space.s)
            }
            .scrollIndicators(.never)
            .scrollBounceBehavior(.basedOnSize)
            .frame(maxHeight: Desk.offers)
            .fixedSize(horizontal: false, vertical: true)
            .onChange(of: picked) { reader.scrollTo(picked) }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .glassEffect(.regular, in: .rect(cornerRadius: Corner.field))
        .overlay {
            RoundedRectangle(cornerRadius: Corner.field).strokeBorder(Paint.raised, lineWidth: Space.hair)
        }
        .onChange(of: offers) { self.picked = 0 }
        .background {
            Keys { key in
                let count = offers.items.count
                switch key {
                case .up: self.picked = (picked + count - 1) % count
                case .down: self.picked = (picked + 1) % count
                case .tab: fill(offers.items[picked])
                case .enter: take(offers.items[picked])
                case .escape: close()
                }
            }
        }
    }
}

private struct DeskOffer: View {
    let offer: Offer
    let store: FactoryStore

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Space.m) {
            HStack(spacing: Space.s) {
                if case .bot(let bot) = offer { InlineFace(look: store.looks[bot], face: .body) }
                Text(verbatim: name).type(.headline).foregroundStyle(Paint.text)
            }
            .frame(width: Desk.term, alignment: .leading)
            Text(verbatim: about)
                .type(.callout)
                .foregroundStyle(Paint.muted)
                .lineLimit(1)
        }
        .padding(.vertical, Space.xs)
        .accessibilityElement(children: .combine)
    }

    private var name: String {
        switch offer {
        case .command(let command): "/\(command.rawValue)"
        case .bot(let bot): inALine(bot)
        case .project(let project): inALine(project)
        }
    }

    private var about: String {
        switch offer {
        case .command(let command): command.about(lead: store.leader.called ?? "A bot")
        case .bot(let bot):
            inALine(store.bots.value?.first { $0.id == bot }?.description ?? "")
        case .project(let project):
            inALine(store.projects.value?.first { $0.name == project }?.about ?? "")
        }
    }
}

/// The keys the list takes before the prompt's field gets them.
private struct Keys: NSViewRepresentable {
    enum Key: UInt16 {
        case up = 126, down = 125, tab = 48, enter = 36, escape = 53
    }

    let pressed: (Key) -> Void

    func makeNSView(context: Context) -> Listener { Listener() }
    func updateNSView(_ view: Listener, context: Context) { view.pressed = pressed }

    final class Listener: NSView {
        var pressed: (Key) -> Void = { _ in }
        private var monitor: Any?

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            stop()
            guard window != nil else { return }
            monitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
                guard let self, event.window === window, let key = Key(rawValue: event.keyCode),
                    // ⇧⏎ is a new line, and what's still being composed is the field's.
                    event.modifierFlags.isDisjoint(with: [.shift, .command, .option, .control]),
                    (window?.firstResponder as? NSTextView)?.hasMarkedText() != true
                else { return event }
                pressed(key)
                return nil
            }
        }

        override func viewWillMove(toWindow new: NSWindow?) {
            super.viewWillMove(toWindow: new)
            if new == nil { stop() }
        }

        private func stop() {
            if let monitor { NSEvent.removeMonitor(monitor) }
            monitor = nil
        }
    }
}
#endif
