import ForgeWire

/// What you set in the Mac app. Each gives what to say if it didn't work.
extension FactoryStore {
    public func set(goesOnAfterLimit: Bool) async -> String? {
        await change(.settingsSet, MacSettings(goOnAfterLimit: goesOnAfterLimit), then: .settings)
    }

    public func set(botsAtOnce: Int) async -> String? {
        await change(.atOnceSet, AtOnceParams(factory: id, runs: botsAtOnce), then: .atOnce)
    }

    public func set(_ routine: String, isOn: Bool) async -> String? {
        let its = NamedRoutineParams(factory: id, name: routine)
        return await change(isOn ? .routineOn : .routineOff, its, then: .routines)
    }

    /// All of them on this Mac, each keeping its own switch.
    public func set(routinesPaused: Bool) async -> String? {
        let its = FactoryParams(factory: id)
        return await change(routinesPaused ? .routinesPause : .routinesResume, its, then: .routines)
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
}
