//! Which face a bot gets (spec §17.4): one of twelve shapes, in one of six
//! hues, both by number. How they're drawn is the clients'.

/// How many shapes there are.
const SHAPES: u8 = 12;
/// How many hues there are.
const HUES: u8 = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Face {
    pub shape: u8,
    pub hue: u8,
}

impl Face {
    /// The face of a new bot `id` beside those the others have: the shape
    /// and the hue its id gives it, each moved on to the next that no other
    /// has. Once all are had, it's the one its id gives.
    pub fn pick(id: &str, others: &[Self]) -> Self {
        let hash = hash(id);
        let shapes = usize::from(SHAPES);
        Self {
            shape: free(hash, SHAPES, |shape| {
                others.iter().any(|o| o.shape == shape)
            }),
            hue: free(hash / shapes, HUES, |hue| {
                others.iter().any(|o| o.hue == hue)
            }),
        }
    }
}

/// FNV-1a: the same number for an id on every Mac and in every version.
fn hash(id: &str) -> usize {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in id.bytes() {
        h ^= u64::from(byte);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    usize::try_from(h % 1_000_003).expect("a number under 1,000,003 fits")
}

/// The first of `count` numbers from `start` on, around, that isn't
/// `taken`; where `start` falls if all are.
fn free(start: usize, count: u8, taken: impl Fn(u8) -> bool) -> u8 {
    let mut numbers: Vec<u8> = (0..count).collect();
    numbers.rotate_left(start % usize::from(count));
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

    /// Those of Forge's own factory, as they were drawn and accepted.
    #[test]
    fn forges_own_bots_have_the_faces_that_were_accepted() {
        let own = [
            ("designer", (4, 1)),
            ("developer", (3, 4)),
            ("domain-expert", (0, 3)),
            ("ios-designer", (2, 5)),
            ("ios-developer", (1, 2)),
            ("lead", (9, 0)),
            ("qa", (5, 2)),
            ("retro-bot", (6, 3)),
            ("reviewer", (7, 5)),
        ];
        assert_eq!(faces(&own.map(|(id, _)| id)), own.map(|(_, face)| face));
    }

    #[test]
    fn twelve_bots_share_no_shape_and_six_no_hue() {
        let ids: Vec<String> = (1..=14).map(|n| format!("bot-{n}")).collect();
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        let team = faces(&ids);
        let mut shapes: Vec<u8> = team[..12].iter().map(|f| f.0).collect();
        shapes.sort_unstable();
        assert_eq!(shapes, (0..12).collect::<Vec<_>>());
        let mut hues: Vec<u8> = team[..6].iter().map(|f| f.1).collect();
        hues.sort_unstable();
        assert_eq!(hues, (0..6).collect::<Vec<_>>());
        // With none free, a bot has what it would have alone.
        for (id, face) in ids.iter().zip(&team).skip(12) {
            assert_eq!([*face], faces(&[id])[..], "{id}");
        }
    }
}
