import SwiftUI

/// A page may begin words in the lead's chat, never send them itself.
enum PhoneTalkAbout: Equatable {
    case bot(String)
    case project(String)
    case card(Int)

    var beginning: String {
        switch self {
        case .bot(let bot): "@\(bot) "
        case .project(let project): "\(project) "
        case .card(let number): "#\(number) "
        }
    }
}

extension EnvironmentValues {
    @Entry var phoneTalk: PhoneTalkAbout?
}
