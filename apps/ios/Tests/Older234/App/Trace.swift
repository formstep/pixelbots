import Observation
import UIKit

@testable import ForgeUI

/// What happened around each page that came, in the order the main thread saw
/// it: the chat's phases, a page that asks to come in and may, the messages'
/// change, and the finger. It's told apart from `Watch`'s own look, which is
/// once a frame and may be late.
@MainActor @Observable
final class Trace: NSObject {
    /// A block for each page. Its lines are in milliseconds from the frame in
    /// which `Watch` saw the page.
    private(set) var report = "nothing"
    @ObservationIgnored private var count: () -> Int = { 0 }
    @ObservationIgnored private var events: [(at: CFTimeInterval, what: String)] = []
    /// The frames in which a page was seen, until what came after is known.
    @ObservationIgnored private var seen: [CFTimeInterval] = []
    @ObservationIgnored private var blocks: [String] = []
    @ObservationIgnored private weak var list: UIScrollView?
    @ObservationIgnored private var last: (at: CFTimeInterval, isDown: Bool, drags: Bool, finger: CGFloat)?
    /// Where what was in view stood before the last page, and the finger.
    @ObservationIgnored private var read: (places: [String: CGFloat], finger: CGFloat) = ([:], 0)
    @ObservationIgnored private var since = Int.max
    private static let before = 1.0
    private static let after = 0.5
    private static let frames = 6
    /// Longer than this between two frames, and the main thread was busy.
    private static let late = 0.025

    func start(_ count: @escaping () -> Int) {
        self.count = count
        ChatMotion.onStep = { [weak self] in self?.notes($0) }
        follows()
    }

    /// Told in the middle of the change, not at the next frame.
    private func follows() {
        withObservationTracking {
            _ = count()
        } onChange: {
            MainActor.assumeIsolated {
                self.notes("messages change")
                Task { self.follows() }
            }
        }
    }

    private func notes(_ what: String) {
        events.append((CACurrentMediaTime(), what))
    }

    /// At each frame, before anything else is made of it.
    func looks(
        at list: UIScrollView, places: [String: CGFloat], before: [String: CGFloat], hasCome: Bool
    ) {
        if self.list !== list {
            self.list = list
            list.panGestureRecognizer.addTarget(self, action: #selector(pans))
        }
        let at = CACurrentMediaTime()
        let finger = list.isDragging ? list.panGestureRecognizer.translation(in: nil).y : 0
        if let last {
            if at - last.at > Self.late { notes("frame, \(ms(at - last.at)) ms after the last") }
            if last.isDown != list.isTracking { notes("frame: isTracking \(list.isTracking)") }
            if last.drags != list.isDragging { notes("frame: isDragging \(list.isDragging)") }
        }
        if hasCome {
            notes("frame: the page is seen, isDragging \(list.isDragging)")
            seen.append(at)
            (read, since) = ((before, last?.finger ?? 0), 0)
        }
        last = (at, list.isTracking, list.isDragging, finger)
        if since < Self.frames {
            since += 1
            let moved = read.places.compactMap { id, y in places[id].map { $0 - y } }
                .max { abs($0) < abs($1) }
            let words = moved.map { "\(Int($0.rounded()))" } ?? "out of view"
            notes("frame: read moved \(words), finger \(Int((finger - read.finger).rounded()))")
        }
        tells(at)
    }

    @objc private func pans(_ pan: UIPanGestureRecognizer) {
        switch pan.state {
        case .began: notes("drag begins, isDragging \(list?.isDragging ?? false)")
        case .ended, .cancelled, .failed: notes("drag ends")
        default: break
        }
    }

    private func tells(_ now: CFTimeInterval) {
        while let page = seen.first, now - page > Self.after {
            seen.removeFirst()
            let lines = events.filter { (page - Self.before...page + Self.after).contains($0.at) }
                .map { "  \(ms($0.at - page)) \($0.what)" }
            blocks.append("page seen at \(page)\n" + lines.joined(separator: "\n"))
            report = blocks.joined(separator: "\n")
        }
    }

    private func ms(_ time: CFTimeInterval) -> String {
        (time * 1_000).formatted(.number.precision(.fractionLength(1)).grouping(.never))
    }
}
