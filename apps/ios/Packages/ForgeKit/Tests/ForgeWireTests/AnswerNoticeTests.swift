import Foundation
import Testing
@testable import ForgeWire

@Test func aDurableAnswerNoticeNamesOnlyTheAskItAnswers() throws {
    let message = try Wire.decode(MessageInfo.self, from: Data("""
        {"seq":1,"id":"answered","channel":"all","ts_ms":1,"author":"forge","author_kind":"forge","text":"You said yes.",
         "approval":{"answers":{"id":7}}}
        """.utf8))
    #expect(message.approval?.answers?.id == 7)
    #expect(message.approval?.asks == nil)
}
