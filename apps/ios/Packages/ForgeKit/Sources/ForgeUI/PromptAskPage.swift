import ForgeText

extension AskPage {
    /// The prompt design quotes a bot's reason. The canonical fields, order,
    /// warnings and answers stay unchanged; nothing else is paraphrased.
    var withQuotedReasons: AskPage {
        var page = self
        page.box = box.map { part in
            guard case .facts(let facts) = part else { return part }
            return .facts(facts.map { fact in
                guard fact.name == "reason", fact.whose == .theirs else { return fact }
                return Fact(fact.name, "“\(fact.value)”", fact.whose)
            })
        }
        return page
    }
}
