import ForgeWire

extension ApprovalInfo {
    /// Local approval needs the actual change or definition, not a notice
    /// that another view might show it. Never fetch an unrelated disk file
    /// and use it as proof of this exact ask.
    public var approvalRefusal: String? {
        if ask.leftOut > 0 {
            return "\(AskPage.leftOut(ask.leftOut)) Approval is unavailable because the Mac hasn't supplied the complete change."
        }
        let missingChange = "Approval is unavailable because the Mac hasn't supplied the complete change."
        switch ask {
        case .permission(let permission):
            switch permission.target {
            case .file(let file) where file.op == .known(.write):
                return file.write?.isComplete == true ? nil : missingChange
            case .edit(let edit):
                return edit.description.map { $0.isComplete ? nil : missingChange } ?? nil
            default: return nil
            }
        case .trust(let trust):
            return trust.diff?.isEmpty == false ? nil : missingChange
        case .text(let text):
            return text.diff.isEmpty ? missingChange : nil
        case .mcpTools(let tools):
            guard !tools.isServerOnly else { return nil }
            return !tools.tools.isEmpty && tools.tools.allSatisfy { $0.schema?.isBlank == false }
                ? nil : "Approval is unavailable because the Mac hasn't supplied every tool's complete input schema."
        default: return nil
        }
    }
}

extension Ask.Write {
    fileprivate var isComplete: Bool {
        more == 0 && added >= 0 && removed >= 0
            && diff.filter { $0.kind == .known(.added) }.count == added
            && diff.filter { $0.kind == .known(.removed) }.count == removed
    }
}

extension String {
    fileprivate var isBlank: Bool { allSatisfy(\.isWhitespace) }
}
