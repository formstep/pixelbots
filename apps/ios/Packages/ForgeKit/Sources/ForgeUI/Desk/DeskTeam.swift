#if os(macOS)
import ForgeText
import ForgeWire

/// A bot page never changes this context: it belongs to the project last
/// opened, or to Chat. The lead has its own fixed row, not a duplicate here.
struct DeskTeam {
    let large: [BotInfo]
    let small: [BotInfo]

    init(_ team: [BotInfo], lead: String?, projectBots: Set<String>, working: Set<String>, waiting: Set<String>) {
        let others = team.filter { $0.id != lead }
        let matters = { (bot: BotInfo) in
            projectBots.contains(bot.id) || working.contains(bot.id) || waiting.contains(bot.id)
                || bot.state?.mark == .asks || bot.state?.mark == .failed
        }
        large = others.filter(matters)
        small = others.filter { !matters($0) }
    }
}
#endif
