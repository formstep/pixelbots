/// How the scanner's camera stands.
enum Camera {
    /// iOS asks you.
    case asking
    /// It isn't on yet, and nothing is said of it.
    case starting
    case on
    /// It didn't start. You may have it try again.
    case failed
    /// It tries again, after that was said.
    case retrying
    /// You said no. iOS's Settings put it right.
    case refused
    /// There's none, or it's restricted.
    case missing

    /// What's said under the finder.
    var words: String {
        switch self {
        case .asking, .starting, .on: "Point the camera at the code on your Mac."
        case .failed, .retrying, .missing: "Pixelbots can't use the camera."
        case .refused: "Pixelbots may not use the camera. Paste the code, or allow the camera in Settings."
        }
    }

    /// Whether the finder looks as if it sees, or soon does.
    var hasPicture: Bool {
        switch self {
        case .asking, .starting, .on: true
        case .failed, .retrying, .refused, .missing: false
        }
    }

    /// Whether trying again may help.
    var canTryAgain: Bool { self == .failed || self == .retrying }
}
