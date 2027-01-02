import ForgeText

extension AskPage {
    /// The prompt design quotes a bot's reason. The canonical fields, order,
    /// warnings and answers stay unchanged; nothing else is paraphrased.
    func forPrompt(onPhone: Bool) -> AskPage {
        var page = self
        page.box = box.map { part in
            guard case .facts(let facts) = part else { return part }
            return .facts(facts.map { fact in
                let command = onPhone && isCommand
                if command, fact.name == "in" { return Fact("Folder", fact.value, fact.whose) }
                guard fact.name == "reason", fact.whose == .theirs else { return fact }
                return Fact(command ? "Reason" : "reason", "“\(fact.value)”", fact.whose)
            })
        }
        return page
    }

    var isCommand: Bool {
        if case .command = box.first { return true }
        return false
    }
}
