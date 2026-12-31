//! Which face a bot gets (spec §17.4): one of 24 shapes, in one of twelve
//! hues, both by number. How they're drawn is the clients'.

use std::ops::Range;

/// How many shapes there are. A client that knows only the first ones draws
/// one of those for each of the rest.
const SHAPES: u8 = 24;
/// How many of the shapes, from 0 on, are all had before a bot gets another.
const FIRST_SHAPES: u8 = 12;
/// How many hues there are.
const HUES: u8 = 12;
/// How many of the hues, from 0 on, are all had before a bot gets another.
const FIRST_HUES: u8 = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Face {
    pub shape: u8,
    pub hue: u8,
}

impl Face {
    /// The face of a new bot `id` beside those the others have: the shape
    /// and the hue its id gives it, each moved on to the next that no other
    /// has. The shape is one of the first twelve and the hue one of the first
    /// six while one of those is free. Once
    /// all are had, it's the one its id gives.
    pub fn pick(id: &str, others: &[Self]) -> Self {
        let hash = hash(id);
        let by_hue = hash / usize::from(FIRST_SHAPES);
        let shapes = [
            around(hash, 0..FIRST_SHAPES),
            around(hash, FIRST_SHAPES..SHAPES),
        ]
        .concat();
        let hues = [
            around(by_hue, 0..FIRST_HUES),
            around(by_hue, FIRST_HUES..HUES),
        ]
        .concat();
        Self {
            shape: free(&shapes, |shape| others.iter().any(|o| o.shape == shape)),
            hue: free(&hues, |hue| others.iter().any(|o| o.hue == hue)),
        }
    }
}

/// FNV-1a: the same number for an id on every Mac and in every version. The
/// modulus is part of the rule and must stay: with another, or none, an id
/// gives another face.
fn hash(id: &str) -> usize {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in id.bytes() {
        h ^= u64::from(byte);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    usize::try_from(h % 1_000_003).expect("a number under 1,000,003 fits")
}

/// All of `numbers`, from where `start` falls among them on, around.
fn around(start: usize, numbers: Range<u8>) -> Vec<u8> {
    let mut numbers: Vec<u8> = numbers.collect();
    let first = start % numbers.len();
    numbers.rotate_left(first);
    numbers
}

/// The first of `numbers` that isn't `taken`; the very first if all are.
fn free(numbers: &[u8], taken: impl Fn(u8) -> bool) -> u8 {
    let free = numbers.iter().copied().find(|n| !taken(*n));
    free.unwrap_or(numbers[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The faces of bots that come one after another.
    fn faces(ids: &[&str]) -> Vec<(u8, u8)> {
        let mut team = Vec::new();
        for id in ids {
            team.push(Face::pick(id, &team));
        }
        team.iter().map(|f| (f.shape, f.hue)).collect()
    }

    /// Those of Forge's own factory, as they were designed (card #195).
    #[test]
    fn forges_own_bots_have_the_faces_designed_for_them() {
        let own = [
            ("designer", (4, 1)),
            ("developer", (3, 4)),
            ("domain-expert", (0, 3)),
            ("ios-designer", (2, 5)),
            ("ios-developer", (1, 2)),
            ("lead", (9, 0)),
            ("qa", (5, 8)),
            ("retro-bot", (6, 9)),
            ("reviewer", (7, 11)),
        ];
        assert_eq!(faces(&own.map(|(id, _)| id)), own.map(|(_, face)| face));
    }

    #[test]
    fn twelve_bots_share_no_shape_and_no_hue() {
        let ids: Vec<String> = (1..=14).map(|n| format!("bot-{n}")).collect();
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        let team = faces(&ids);
        let mut shapes: Vec<u8> = team[..12].iter().map(|f| f.0).collect();
        shapes.sort_unstable();
        assert_eq!(shapes, (0..12).collect::<Vec<_>>());
        // The first six bots have the first six hues, the next six the rest.
        for (bots, expected) in [(0..6, 0..6), (6..12, 6..12)] {
            let mut hues: Vec<u8> = team[bots].iter().map(|f| f.1).collect();
            hues.sort_unstable();
            assert_eq!(hues, expected.collect::<Vec<_>>());
        }
        // Those after them have a shape of the rest, and with no hue free, the
        // one they would have alone.
        for (id, face) in ids.iter().zip(&team).skip(12) {
            assert!(face.0 >= 12, "{id}");
            assert_eq!(face.1, faces(&[id])[0].1, "{id}");
        }
        assert_ne!(team[12].0, team[13].0);
    }

    #[test]
    fn one_of_the_first_six_hues_that_is_free_again_goes_before_the_rest() {
        // All of the first six but 3, and one of the rest.
        let others = [0, 1, 2, 4, 5, 6].map(|hue| Face { shape: 0, hue });
        for id in ["lead", "designer", "developer", "qa", "reviewer"] {
            assert_eq!(Face::pick(id, &others).hue, 3, "{id}");
        }
    }
}
