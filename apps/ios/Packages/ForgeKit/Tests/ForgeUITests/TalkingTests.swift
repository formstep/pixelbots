import AVFoundation
import SwiftUI
import ForgeDemo
import Testing

@testable import ForgeStore
@testable import ForgeUI

/// Hold to talk, with made-up ears: what stands in the prompt, and when
/// nobody listens.
@MainActor
struct TalkingTests {
    /// The button is in the prompt, and says that it listens. Your words come
    /// in at the end of the hint's place.
    @Test func thePromptShowsThatItListens() async throws {
        let demo = try await Demo()
        let whereabouts = at(.projects)
        let stage = try await Stage(
            ProjectsScreen(session: demo.session, store: demo.store), of: demo.session, .dark, whereabouts,
            ears: .hearing("Add a dark theme to the shop"))
        try stage.picture().keep("talk")
        let button = try #require(try await stage.heard().first { $0.label == "Talk" })
        #expect(button.frame.width == Space.tap && button.frame.height == Space.tap)
        button.press()
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label == "Stop listening" } && !heard.contains { $0.label == "Talk" })
        try stage.picture().keep("talk-listening")
        #expect(whereabouts.draft == "Add a dark theme to the shop")
    }

    /// Where the phone doesn't know your language, the words start at the edge.
    @Test func withoutEarsThereIsNoButton() async throws {
        let demo = try await Demo()
        let stage = try await Stage(
            ProjectsScreen(session: demo.session, store: demo.store), of: demo.session, .dark, at(.projects), ears: nil)
        #expect(try await !stage.heard().contains { $0.label == "Talk" })
        try stage.picture().keep("talk-none")
    }

    private func at(_ tab: Tabs) -> Whereabouts {
        let whereabouts = Whereabouts()
        whereabouts.tap(tab)
        return whereabouts
    }

    /// Ears that hear what the test says.
    @MainActor
    fileprivate final class Heard: Listening {
        let sound: AsyncStream<Sound>
        private let more: AsyncStream<Sound>.Continuation
        private(set) var isClosed = false

        init() { (sound, more) = AsyncStream.makeStream() }

        func close() {
            isClosed = true
            more.finish()
        }
    }

    @MainActor
    private final class Room {
        var text: String
        var now = ContinuousClock.now
        /// Those that listened.
        private(set) var all: [Heard] = []
        private var takes: [@MainActor (String) -> Void] = []
        private var ends: any Error & Sendable
        private let fails: Bool
        let mayHear: Bool
        lazy var talk = Talking { [unowned self] in now }

        init(_ text: String = "", mayHear: Bool = true, fails: (any Error & Sendable)? = nil) {
            (self.text, self.mayHear) = (text, mayHear)
            (self.fails, ends) = (fails != nil, fails ?? Hearing.Failure.language)
        }

        var words: Binding<String> { Binding { self.text } set: { self.text = $0 } }

        var ears: Ears {
            let (mayHear, failure) = (mayHear, fails ? ends : nil)
            return Ears(
                mayHear: { mayHear },
                listen: {
                    let heard = Heard()
                    self.all.append(heard)
                    return heard
                },
                words: { sound, take in
                    if let failure { throw failure }
                    await self.hears(take)
                    for await _ in sound {}
                })
        }

        private func hears(_ take: @escaping @MainActor (String) -> Void) { takes.append(take) }

        /// Holds the button until somebody listens.
        func hold() async {
            talk.begin(words, ears)
            let before = takes.count
            for _ in 0..<1_000 where takes.count == before { await Task.yield() }
            #expect(takes.count == before + 1)
        }

        func say(_ words: String) { takes.last?(words) }

        func letGo(after held: Duration = .seconds(2)) async {
            now += held
            talk.end()
            await talk.finished()
        }
    }

    @Test func whatYouSayStandsInThePromptAndGoesAfterWhatWasThere() async {
        for (before, after) in [("", "hello there"), ("Say", "Say hello there"), ("Say ", "Say hello there")] {
            let room = Room(before)
            await room.hold()
            #expect(room.talk.isOn)
            room.say(" hello")
            room.say(" hello there")
            #expect(room.text == after)
            await room.letGo()
            #expect(room.text == after && !room.talk.isOn && !room.talk.saysProblem)
            #expect(room.all.map(\.isClosed) == [true])
        }
    }

    @Test func lettingGoBeforeTheFirstWordLeavesThePromptAsItWas() async {
        let room = Room("A draft")
        await room.hold()
        room.say("")
        await room.letGo()
        #expect(room.text == "A draft" && !room.talk.saysProblem)
    }

    @Test func aTapSaysToHoldIt() async {
        let room = Room()
        await room.hold()
        await room.letGo(after: .milliseconds(100))
        #expect(room.talk.problem == .short && room.talk.saysProblem && room.text.isEmpty)
    }

    /// The last word can come once you've sent the message.
    @Test func nothingIsPutBackOnceYouSentOrChangedIt() async {
        let room = Room()
        await room.hold()
        room.say("hello")
        room.text = ""
        room.say("hello there")
        #expect(room.text.isEmpty)
        room.text = "hello, all"
        room.say("hello there you")
        #expect(room.text == "hello, all")
        await room.letGo()
    }

    @Test func aNoToTheMicrophoneSaysWhereToAllowItAndHearsNothing() async {
        let room = Room("A draft", mayHear: false)
        room.talk.begin(room.words, room.ears)
        await room.talk.finished()
        #expect(room.talk.problem == .microphone && room.talk.saysProblem)
        #expect(room.all.isEmpty && !room.talk.isOn && room.text == "A draft")
    }

    /// The system's question takes the touch away.
    @Test func lettingGoWhileTheSystemAsksHearsNothing() async {
        let room = Room()
        room.talk.begin(room.words, room.ears)
        await room.letGo()
        #expect(room.all.isEmpty && !room.talk.isOn && !room.talk.saysProblem)
    }

    @Test func whatCantBeHeardIsSaid() async {
        let all: [(any Error & Sendable, Talking.Problem)] = [
            (Hearing.Failure.language, .language), (Hearing.Failure.microphone, .microphone),
            (CancellationError(), .unheard),
        ]
        for (error, problem) in all {
            let room = Room("A draft", fails: error)
            room.talk.begin(room.words, room.ears)
            await room.talk.finished()
            #expect(room.talk.problem == problem && room.talk.saysProblem && !room.talk.isOn)
            #expect(room.all.map(\.isClosed) == [true] && room.text == "A draft")
        }
    }

    @Test func theNextTimeStartsOnceTheLastIsHeard() async {
        let room = Room()
        await room.hold()
        room.say("one")
        room.now += .seconds(1)
        room.talk.end()
        // The first isn't over yet: its last word is still to come.
        await room.hold()
        #expect(room.all.count == 2 && room.all[0].isClosed && room.talk.isOn)
        room.say("two")
        #expect(room.text == "one two")
        await room.letGo()
        #expect(room.all[1].isClosed && !room.talk.isOn)
    }
}

extension Ears {
    /// Ears that hear these words once you begin, and nothing else.
    static func hearing(_ words: String? = nil) -> Ears {
        Ears(
            mayHear: { true }, listen: { TalkingTests.Heard() },
            words: { sound, take in
                if let words { await take(words) }
                for await _ in sound {}
            })
    }
}
