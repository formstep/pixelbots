import Observation
import UIKit

/// Looks at each frame where the messages stand, and whether those in view
/// keep their place after older ones came in: `KeptPlace` says what that is.
@MainActor @Observable
final class Watch: NSObject {
    /// "‹pages> pages, ‹most> points, ‹lost> lost, ‹dragged> dragged" over all
    /// pages that came, and a line for each with what was seen of it.
    private(set) var report = "nothing"
    @ObservationIgnored private var count: () -> Int = { 0 }
    @ObservationIgnored private var link: CADisplayLink?
    @ObservationIgnored private weak var list: UIScrollView?
    @ObservationIgnored private var before: (count: Int, look: KeptPlace.Look) = (0, .init())
    @ObservationIgnored private var pages: [KeptPlace] = []
    @ObservationIgnored private var finger: CGFloat = 0
    /// Whether a finger dragged when the messages changed since the last
    /// frame. A frame may be late, and see a finger that came after them.
    @ObservationIgnored private var changedUnderFinger: Bool?

    func start(_ count: @escaping () -> Int) {
        self.count = count
        follows()
        let link = CADisplayLink(target: self, selector: #selector(look))
        link.add(to: .main, forMode: .common)
        self.link = link
    }

    /// Told in the middle of the change, not at the next frame.
    private func follows() {
        withObservationTracking {
            _ = count()
        } onChange: {
            MainActor.assumeIsolated {
                self.changedUnderFinger =
                    self.changedUnderFinger == true || self.list?.isDragging == true
                Task { self.follows() }
            }
        }
    }

    @objc private func look() {
        guard let window = UIApplication.shared.connectedScenes
            .compactMap({ ($0 as? UIWindowScene)?.keyWindow }).first,
            let list = scrolls(in: window).max(by: { $0.contentSize.height < $1.contentSize.height })
        else { return }
        if self.list !== list {
            self.list = list
            list.panGestureRecognizer.addTarget(self, action: #selector(pans))
        }
        if list.isDragging { finger = list.panGestureRecognizer.translation(in: nil).y }
        let motion: KeptPlace.Motion =
            list.isDragging ? .dragged : list.isDecelerating ? .runsOn : .still
        let now = (
            count: count(),
            look: KeptPlace.Look(places: places(in: list), finger: finger, motion: motion)
        )
        defer { (before, changedUnderFinger) = (now, nil) }
        let hasCome = before.count > 0 && now.count > before.count
        if hasCome {
            pages.append(
                KeptPlace(
                    after: before.look, isUnderFinger: changedUnderFinger ?? list.isDragging))
        }
        guard let last = pages.indices.last, !pages[last].isOver else { return }
        pages[last].sees(now.look)
        if hasCome || pages[last].isOver { tells() }
    }

    /// Where the finger leaves is told only here, not at the next frame.
    @objc private func pans(_ pan: UIPanGestureRecognizer) {
        if pan.state == .ended || pan.state == .cancelled { finger = pan.translation(in: nil).y }
    }

    private func tells() {
        let most = Int((pages.map(\.most).max() ?? 0).rounded(.up))
        let lost = pages.count { $0.isLost }
        let dragged = pages.count { $0.isUnderFinger }
        let lines = pages.map { page in
            "  \(page.isUnderFinger ? "under a finger" : "page"): \(page.story.joined(separator: " "))"
                + (page.isOver ? "" : " unfinished")
        }
        report = (["\(pages.count) pages, \(most) points, \(lost) lost, \(dragged) dragged"] + lines)
            .joined(separator: "\n")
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
