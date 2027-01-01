import Testing

@testable import ForgeLink
@testable import ForgeStore

/// What comes of the codes the camera sees, by a clock of the test's own
/// (docs/spec-ios.md §5.1).
@Suite struct CodeScanTests {
    private static let wrong = "That isn't a Pixelbots pairing code."
    private static let newer = "This code is from a newer version of Pixelbots. Update the app."
    private static let other = "https://example.com"

    private let began = ContinuousClock.now
    private let keeper = FakeKeeper()

    private func started(tried: String? = nil) -> CodeScan {
        var scan = CodeScan(tried: tried)
        scan.start(at: began)
        return scan
    }

    private func look(_ scan: inout CodeScan, _ texts: [String], at seconds: Double) -> String? {
        scan.look(at: texts, began + .seconds(seconds), reading: keeper.reading)
    }

    @Test func aCodeIsTakenAtOnceAndOnce() {
        var scan = started()
        #expect(look(&scan, [], at: 0) == nil)
        #expect(look(&scan, ["FORGE1:x"], at: 0.1) == "FORGE1:x")
        #expect(look(&scan, ["FORGE1:x"], at: 0.3) == nil, "the scanner is on its way out")
        scan.start(at: began + .seconds(1))
        #expect(look(&scan, ["FORGE1:x"], at: 1.1) == nil)
    }

    /// Each kind of code that isn't a pairing code is never taken, and said
    /// only once it stays in view.
    @Test(arguments: [
        other, "WIFI:T:WPA;S:home;P:secret;;", "just words", "FORGE1:", "FORGE1:broken",
        "forge1:x", "FORGE", "",
    ])
    func aWrongCodeIsSaidAfterTwoSecondsAndNeverTaken(text: String) {
        var scan = started()
        for tenth in 0..<20 {
            #expect(look(&scan, [text], at: Double(tenth) / 10) == nil && scan.problem == nil)
        }
        #expect(look(&scan, [text], at: 2) == nil && scan.problem == Self.wrong)
        #expect(look(&scan, [text], at: 60) == nil && scan.problem == Self.wrong)
    }

    @Test func aNewerForgesCodeIsSaidAtOnceAndNeverTaken() {
        var scan = started()
        #expect(look(&scan, [Self.other, "FORGE2:x"], at: 0) == nil && scan.problem == Self.newer)
        #expect(look(&scan, [Self.other, "FORGE2:x"], at: 3) == nil && scan.problem == Self.newer)
    }

    /// The camera loses a code for a moment now and then.
    @Test func whatsWrongIsSaidUntilItsGoneForASecond() {
        var scan = started()
        _ = look(&scan, [Self.other], at: 0)
        _ = look(&scan, [], at: 0.9)
        _ = look(&scan, [Self.other], at: 1)
        _ = look(&scan, [Self.other], at: 2)
        #expect(scan.problem == Self.wrong, "a gap doesn't begin it anew")
        _ = look(&scan, [], at: 2.9)
        #expect(scan.problem == Self.wrong)
        _ = look(&scan, [], at: 3)
        #expect(scan.problem == nil)
        _ = look(&scan, [Self.other], at: 3.1)
        #expect(scan.problem == nil, "and then it takes two seconds again")

        var gone = started()
        _ = look(&gone, [Self.other], at: 0)
        _ = look(&gone, [Self.other], at: 1.5)
        _ = look(&gone, [], at: 2.1)
        #expect(gone.problem == nil, "it wasn't in view for two")
    }

    @Test func aCodeWinsOverAWrongOneBesideIt() {
        var scan = started()
        _ = look(&scan, [Self.other, "FORGE2:x"], at: 0)
        #expect(look(&scan, [Self.other, "FORGE2:x", "FORGE1:x"], at: 3) == "FORGE1:x")
        #expect(scan.problem == nil)
    }

    /// Else a failed pairing would begin again by itself, over and over.
    @Test func theCodeJustTriedWaitsUntilItWasOutOfView() {
        var scan = started(tried: "FORGE1:\n x")
        for second in [0.5, 5, 60] {
            #expect(look(&scan, ["FORGE1:x"], at: second) == nil && scan.problem == nil)
        }
        #expect(look(&scan, [], at: 60.9) == nil)
        #expect(look(&scan, ["FORGE1:x"], at: 60.95) == nil, "it was only lost for a moment")
        #expect(look(&scan, [], at: 61.95) == nil)
        #expect(look(&scan, ["FORGE1:x"], at: 62) == "FORGE1:x")
    }

    /// The camera takes a while to see anything, at first and after a pause.
    @Test func aCodeThatWasntSeenYetIsntGone() {
        var scan = started(tried: "FORGE1:x")
        #expect(look(&scan, [], at: 2.5) == nil)
        #expect(look(&scan, ["FORGE1:x"], at: 2.6) == nil)
        scan.start(at: began + .seconds(30))
        #expect(look(&scan, [], at: 30.1) == nil)
        #expect(look(&scan, ["FORGE1:x"], at: 32) == nil, "nobody looked meanwhile")
        // Not before the camera at all: it's free after that.
        var away = started(tried: "FORGE1:x")
        #expect(look(&away, [], at: 4) == nil)
        #expect(look(&away, ["FORGE1:x"], at: 4.1) == "FORGE1:x")
    }

    @Test func anotherCodeIsTakenAtOnceAfterAFailure() {
        var scan = started(tried: "FORGE1:old")
        #expect(look(&scan, ["FORGE1:x"], at: 0) == "FORGE1:x")
    }

    @Test func aPauseClearsWhatWasSaid() {
        var scan = started()
        _ = look(&scan, ["FORGE2:x"], at: 0)
        #expect(scan.problem != nil)
        scan.start(at: began + .seconds(9))
        #expect(scan.problem == nil)
    }
}
