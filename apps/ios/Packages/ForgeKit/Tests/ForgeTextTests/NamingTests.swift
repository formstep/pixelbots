import ForgeText
import Testing

/// The cases of crates/forge/src/folders.rs, so that a factory made here has
/// the id one made in a terminal has.
@Test(arguments: [
    ("shop", "shop"), ("Web App_2", "web-app-2"), ("next.js", "next-js"), ("2048-game", "game"),
    ("a--b--", "a-b"), ("Smørebrød", "sm-rebr-d"), ("2048", nil), ("..", nil), ("", nil),
] as [(String, String?)])
func aFoldersNameGivesItsId(name: String, id: String?) {
    #expect(name.asId == id)
}

@Test func anIdIsNoLongerThanForgedTakes() {
    #expect(String(repeating: "a", count: 90).asId?.count == 63)
}
