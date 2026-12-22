//! Numbers that look random and are the same in every run, for tests that
//! try many texts.

/// A sequence fixed by `seed`: each call gives the next number, from 0 to
/// just below the one it's called with, which can't be 0.
pub fn numbers(seed: u32) -> impl FnMut(usize) -> usize {
    let mut state = seed;
    move |below| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        // The low bits repeat soonest.
        usize::try_from(state >> 16).expect("16 bits") % below
    }
}
