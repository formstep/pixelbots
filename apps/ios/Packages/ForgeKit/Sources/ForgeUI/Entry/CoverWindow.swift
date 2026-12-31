#if os(iOS)
import ForgeStore
import SwiftUI
import UIKit

/// The cover in a window of its own, over sheets and the scanner too: those
/// stand over every view of the app's own window.
struct CoverWindow: UIViewRepresentable {
    let entry: Entry
    /// Passed on, so that a change of them updates the window.
    let isCovered: Bool
    let isLocked: Bool

    func makeUIView(context: Context) -> CoverAnchor { CoverAnchor(entry) }

    func updateUIView(_ anchor: CoverAnchor, context: Context) {
        anchor.isCovered = isCovered
        if isLocked { anchor.putKeyboardAway() }
    }

    static func dismantleUIView(_ anchor: CoverAnchor, coordinator: ()) { anchor.end() }
}

/// Finds the scene the app is in, and holds the window over it.
final class CoverAnchor: UIView {
    private let entry: Entry
    private var cover: UIWindow?

    var isCovered = false {
        didSet { if isCovered != oldValue { show() } }
    }

    init(_ entry: Entry) {
        self.entry = entry
        super.init(frame: .zero)
        isUserInteractionEnabled = false
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("it's only made in code") }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        guard cover == nil, let scene = window?.windowScene else { return }
        let hosting = UIHostingController(rootView: Cover(entry: entry))
        hosting.view.backgroundColor = .clear
        // VoiceOver reads nothing that's under it.
        hosting.view.accessibilityViewIsModal = true
        let cover = UIWindow(windowScene: scene)
        cover.rootViewController = hosting
        // Over alerts and the keyboard as well.
        cover.windowLevel = UIWindow.Level(rawValue: .greatestFiniteMagnitude)
        self.cover = cover
        // Told by the system itself, as iOS takes its picture right after.
        let center = NotificationCenter.default
        center.addObserver(
            self, selector: #selector(isLeft), name: UIScene.willDeactivateNotification, object: scene)
        center.addObserver(
            self, selector: #selector(isGone),
            name: UIScene.didEnterBackgroundNotification, object: scene)
        show()
    }

    @objc private func isLeft() {
        entry.becameInactive()
        isCovered = entry.isCovered
    }

    @objc private func isGone() {
        entry.wentToBack()
        isCovered = entry.isCovered
        putKeyboardAway()
    }

    /// Its suggestions are made of what you write.
    func putKeyboardAway() { window?.endEditing(true) }

    func end() {
        cover?.isHidden = true
        cover = nil
    }

    private func show() {
        guard let cover else { return }
        cover.layer.removeAllAnimations()
        if isCovered {
            cover.alpha = 1
            cover.isHidden = false
            return
        }
        guard !cover.isHidden else { return }
        UIView.animate(withDuration: Motion.fadeTime) {
            cover.alpha = 0
        } completion: { [weak self] _ in
            if self?.isCovered == false { cover.isHidden = true }
        }
    }
}
#endif
