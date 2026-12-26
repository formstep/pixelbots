import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// A bot: who it is, what it used today, and its runs (docs/spec-ios.md
/// §5.10). It's no chat: what's written here goes to the lead, about it.
/// What it may do and its instructions aren't on the wire for a phone yet.
struct BotScreen: View {
    let session: Session
    let store: FactoryStore
    let bot: String
    let tab: Tabs

    private var old: String { "@\(bot)" }

    private var isLead: Bool { store.lead?.id == bot }

    var body: some View {
        let known = store.bots.value?.first { $0.id == bot }
        let isGone = store.bots.value != nil && known == nil
        Page(
            session, store, tab,
            needs: [
                .bots, .projects, .runs, .usage, .asks, .boards, .newest(in: old),
            ],
            // The lead is told about others, and asked about itself.
            writer: isGone || isLead ? nil : Writer(store, onBot: bot),
            problems: [store.bots.problem, store.runs.problem, store.usage.problem],
            isRead: known == nil ? isGone : store.runs.isSettled
        ) { seen in
            if let known { head(known, seen) }
        } content: { seen in
            if isGone {
                EmptyLine("\(inALine(bot)) isn't there any more.")
            } else {
                runs(seen)
                // The lead's own is its chat, on its tab.
                if !isLead, store[newest: old].value?.isEmpty == false {
                    Opening(place: .old(bot), spoken: "Its old chat") {
                        Row(hasLead: false) {
                        } main: {
                            RowText(title: Text("Its old chat"))
                        } tail: {
                            Opens()
                        }
                    }
                    .padding(.top, Space.xxxl)
                }
            }
        }
    }

    private func head(_ bot: BotInfo, _ seen: Seen) -> some View {
        let spark = Spark(look: seen.sparks[bot.id])
        let used = store.usage.value?.byBot?.first { $0.name == bot.id }
        return VStack(alignment: .leading, spacing: Fixed.markRoom) {
            Text(verbatim: String(spark.shown(at: .now, isStill: true)))
                .font(Measures.spark(Fixed.bigSpark))
                .foregroundStyle(spark.paint)
                .frame(height: Fixed.bigSpark * Fixed.bigSparkLine)
                .padding(.bottom, Space.xs)
                .accessibilityHidden(true)
            Text(verbatim: store.leader.shown(bot.id))
                .type(.title2)
                .foregroundStyle(Paint.text)
                .accessibilityAddTraits(.isHeader)
            Text(verbatim: flowing(bot.description))
                .type(.subheadline)
                .foregroundStyle(Paint.muted)
            if let used {
                Facts(facts: [Facts.Fact(name: "today", value: used.words)])
                    .padding(.top, Space.l)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.top, Space.xs)
    }

    @ViewBuilder
    private func runs(_ seen: Seen) -> some View {
        SectionLabel(name: "Runs")
        let its = (store.runs.value ?? []).filter { $0.bot == bot }
            .sorted { $0.number > $1.number }
        if its.isEmpty { EmptyLine("No runs lately.") }
        ForEach(its, id: \.number) { run in
            let told = seen.told(ofBot: run)
            Opening(
                place: told.opens,
                spoken: [told.name, told.second?.spoken].compactMap(\.self).joined(separator: ", ")
            ) {
                Row(hasLead: false) {
                } main: {
                    RowText(
                        title: .numbered(told.number, told.title), second: told.second,
                        titleLines: 2)
                } tail: {
                }
            }
        }
    }
}
