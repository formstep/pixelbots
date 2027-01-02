import ForgeText
import ForgeWire

extension ResultInfo {
    /// In a project the heading already names the project.
    func caption(at moment: Moment, showingBot: Bool = false) -> String {
        ["#\(card)", showingBot ? inALine(bot) : nil, moment.heading(atMs)]
            .compactMap(\.self).joined(separator: " · ")
    }
}
