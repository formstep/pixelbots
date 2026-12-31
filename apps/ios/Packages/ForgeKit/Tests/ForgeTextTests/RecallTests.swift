import Testing
@testable import ForgeText
@testable import ForgeWire

@Test func arrowsRecallOnlyYourWordsAndNeverSend() {
    var recall = Recall()
    let messages = [
        MessageInfo(author: "you", authorKind: .known(.you), text: "first"),
        MessageInfo(author: "developer", authorKind: .known(.bot), text: "reply"),
        MessageInfo(author: "you", authorKind: .known(.shell), text: "output"),
        MessageInfo(author: "you", authorKind: .known(.you), text: "last")
    ]
    #expect(recall.move(older: true, draft: "draft", messages: messages) == nil)
    #expect(recall.move(older: false, draft: "", messages: messages) == nil)
    #expect(recall.move(older: true, draft: "", messages: messages) == "last")
    #expect(recall.move(older: true, draft: "last", messages: []) == "first", "snapshot of this chat")
    #expect(recall.move(older: true, draft: "first", messages: []) == "first")
    #expect(recall.move(older: false, draft: "first", messages: []) == "last")
    #expect(recall.move(older: false, draft: "last", messages: []) == "")
}

@Test func editingEndsRecallEvenIfTheWordsAreChangedBack() {
    var recall = Recall()
    let messages = [MessageInfo(author: "you", authorKind: .known(.you), text: "last")]
    #expect(recall.move(older: true, draft: "", messages: messages) == "last")
    recall.edited("last!")
    recall.edited("last")
    #expect(recall.move(older: true, draft: "last", messages: messages) == nil)
    #expect(recall.move(older: false, draft: "last", messages: messages) == nil)
    #expect(recall.move(older: true, draft: "", messages: []) == nil)
}
