#if os(macOS)
import ForgeText
import ForgeWire

extension ResultInfo {
    func caption(at moment: Moment) -> String {
        "\(inALine(project)) · \(moment.relativeDay(atMs))"
    }
}
#endif
