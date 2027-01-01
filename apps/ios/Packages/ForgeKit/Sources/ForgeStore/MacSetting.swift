import ForgeLink
import ForgeWire

/// What you set, start and take back in the Mac app. Each gives what to say if it didn't work.
extension FactoryStore {
    public func set(goesOnAfterLimit: Bool) async -> String? {
        await change(.settingsSet, MacSettings(goOnAfterLimit: goesOnAfterLimit), then: .settings)
    }

    public func set(botsAtOnce: Int) async -> String? {
        await change(.atOnceSet, AtOnceParams(factory: id, runs: botsAtOnce), then: .atOnce)
    }

    public func set(_ routine: String, isOn: Bool) async -> String? {
        let its = NamedRoutineParams(factory: id, name: routine)
        return await changeRoutine(isOn ? .routineOn : .routineOff, its)
    }

    /// All of them on this Mac, each keeping its own switch.
    public func set(routinesPaused: Bool) async -> String? {
        let its = FactoryParams(factory: id)
        return await changeRoutine(routinesPaused ? .routinesPause : .routinesResume, its)
    }

    /// Chat shortcuts can arrive before the page has ever loaded. Check the
    /// current host for both entry points before changing its switches.
    private func changeRoutine(_ method: DeskMethod, _ params: some Encodable & Sendable) async -> String? {
        guard isHere else { return Unanswered.noWay.said }
        do {
            let list: RoutineList = try await link.call(.routineList, FactoryParams(factory: id))
            if list.here {
                routineChangeProblem = await change(method, params, then: .routines)
            } else {
                ask(.routines)
                routineChangeProblem = "This Mac doesn’t run the factory’s routines."
            }
        } catch {
            routineChangeProblem = Self.words(for: error) ?? Self.notReached
        }
        return routineChangeProblem
    }

    /// Starts what a routine starts, now.
    public func start(_ routine: String) async -> String? {
        let its = NamedRoutineParams(factory: id, name: routine)
        return await change(.routineRunNow, its, then: .fires(of: routine))
    }

    /// Lets a run that stopped on its way go on from where it was.
    public func goOn(with run: RunSummary) async -> String? {
        await change(.runResume, OneRunParams(factory: id, run: run.number), then: .run(run.number))
    }

    /// Takes back your yes to a card whose work is on its way in.
    public func takeBack(card: Int) async -> String? {
        await change(.cardTakeBack, CardParams(factory: id, number: card), then: .card(card))
    }

    /// Pauses the workflow a card goes through, or lets it go on.
    public func set(_ flow: CardWorkflowRun, of card: Int, isPaused: Bool) async -> String? {
        let its = CardParams(factory: id, number: flow.number)
        return await change(isPaused ? .workflowPause : .workflowResume, its, then: .card(card))
    }
}
