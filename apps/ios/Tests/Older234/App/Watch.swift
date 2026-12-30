import Observation
import UIKit

/// Looks at each frame where the messages stand, and how far those in view
/// have moved in any of the first frames after older ones came in. They come
/// only once nothing moves the chat, so that's not at all, until a finger
/// drags it again.
@MainActor @Observable
final class Watch: NSObject {
    /// "‹pages> pages, ‹most> points, ‹lost> lost, ‹dragged> dragged", over all
    /// pages that came, where lost are those after which nothing was left of
    /// what was in view. Dragged are those that came while a finger dragged:
    /// none may, and how far what's read moves can't be told of them.
    private(set) var report = "nothing"
    let trace = Trace()
    @ObservationIgnored private var count: () -> Int = { 0 }
    @ObservationIgnored private var link: CADisplayLink?
    @ObservationIgnored private var before: (count: Int, places: [String: CGFloat]) = (0, [:])
    @ObservationIgnored private var pages = 0
    @ObservationIgnored private var most: CGFloat = 0
    @ObservationIgnored private var lost = 0
    @ObservationIgnored private var dragged = 0
    /// What was in view before the last page came, and the frames since.
    @ObservationIgnored private var read: [String: CGFloat] = [:]
    @ObservationIgnored private var since = Int.max
    private static let frames = 4

    func start(_ count: @escaping () -> Int) {
        self.count = count
        trace.start(count)
        let link = CADisplayLink(target: self, selector: #selector(look))
        link.add(to: .main, forMode: .common)
        self.link = link
    }

    @objc private func look() {
        guard let window = UIApplication.shared.connectedScenes
            .compactMap({ ($0 as? UIWindowScene)?.keyWindow }).first,
            let list = scrolls(in: window).max(by: { $0.contentSize.height < $1.contentSize.height })
        else { return }
        let now = (count: count(), places: places(in: list))
        defer { before = now }
        let hasCome = before.count > 0 && now.count > before.count
        trace.looks(at: list, places: now.places, before: before.places, hasCome: hasCome)
        if hasCome {
            (pages, since, read) = (pages + 1, 0, before.places)
            if list.isDragging {
                dragged += 1
                tells()
            }
        }
        if list.isDragging { since = .max }
        guard since < Self.frames else { return }
        since += 1
        // The first is asked in the middle of its layout: where the day stood
        // on top, everything is said to be some 100 points higher. That's
        // never drawn. A film of the Simulator, with a mark in it for each of
        // these frames, has every message in its place from the first on.
        guard since > 1 else { return }
        let moved = read.compactMap { id, y in now.places[id].map { abs($0 - y) } }
        if moved.isEmpty { lost += 1 }
        most = max(most, moved.max() ?? 0)
        tells()
    }

    private func tells() {
        report = "\(pages) pages, \(Int(most.rounded(.up))) points, \(lost) lost, \(dragged) dragged"
    }

    private func scrolls(in view: UIView) -> [UIScrollView] {
        ((view as? UIScrollView).map { [$0] } ?? []) + view.subviews.flatMap { scrolls(in: $0) }
    }

    /// The messages in view and where each begins, as VoiceOver has them.
    private func places(in view: NSObject) -> [String: CGFloat] {
        var found: [String: CGFloat] = [:]
        var seen: Set<ObjectIdentifier> = []
        func walk(_ any: NSObject, _ depth: Int) {
            guard depth < 30, seen.insert(ObjectIdentifier(any)).inserted else { return }
            if let label = any.accessibilityLabel, label.hasPrefix("Message ") {
                let y = any.accessibilityFrame.minY
                if (0...900).contains(y) { found[label] = y }
            }
            let elements = any.accessibilityElements?.compactMap { $0 as? NSObject } ?? []
            for element in elements { walk(element, depth + 1) }
            if elements.isEmpty, let view = any as? UIView {
                for view in view.subviews { walk(view, depth + 1) }
            }
        }
        walk(view, 0)
        return found
    }
}
