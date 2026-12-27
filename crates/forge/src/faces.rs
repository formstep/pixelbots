//! Bots' faces as characters (spec §17.4): twelve shapes of 6×3 pixels.
//!
//! They're small, in three cells on one row, or big, in six cells on two.
//! Which face a bot has is forged's to pick, and its hue is the `Theme`'s.
//!
//! A face is a top, a row of eyes and feet. The eyes are the same on every
//! face, so the other two say who it is.

/// A row of pixels, `#` for each one that's there.
type Pixels = &'static str;

/// The outline of a face.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shape {
    top: Pixels,
    feet: Pixels,
    /// The small face where sextants don't draw. It's drawn by hand: two rows
    /// of pixels can't hold all of the three.
    quadrants: &'static str,
}

const fn shape(top: Pixels, feet: Pixels, quadrants: &'static str) -> Shape {
    Shape {
        top,
        feet,
        quadrants,
    }
}

/// The shapes by number, as forged sends it: their order must stay.
const SHAPES: [Shape; 12] = [
    // robot, hound, mouse, cat
    shape("######", "##..##", "█▀█"),
    shape("#....#", "##..##", "▙█▟"),
    shape("##..##", ".#..#.", "▚▀▞"),
    shape("#....#", ".####.", "▚▄▞"),
    // block, squid, bear, fox
    shape("######", ".####.", "▜█▛"),
    shape(".####.", "#....#", "▞▀▚"),
    shape("##..##", "######", "█▄█"),
    shape("##..##", "..##..", "▀▄▀"),
    // chick, dome, bug, beetle
    shape(".####.", ".#..#.", "▐▀▌"),
    shape(".####.", "######", "▟█▙"),
    shape(".#..#.", ".####.", "▐▄▌"),
    shape(".#..#.", "##..##", "▞▄▚"),
];

/// How a face looks at you.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Eyes {
    /// Both open: a still face.
    Open,
    LeftClosed,
    RightClosed,
}

impl Eyes {
    /// The eyes of a face that looks left and right, at this tick of the TUI:
    /// each look lasts two.
    pub fn looking(tick: usize) -> Self {
        match tick / 2 % 4 {
            1 => Self::LeftClosed,
            3 => Self::RightClosed,
            _ => Self::Open,
        }
    }

    fn pixels(self) -> Pixels {
        match self {
            Self::Open => "#.##.#",
            Self::LeftClosed => "####.#",
            Self::RightClosed => "#.####",
        }
    }
}

/// The characters a small face is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Characters {
    /// Six pixels a cell: every pixel of a face.
    Sextants,
    /// Four pixels a cell, for a terminal that may not draw sextants. Such a
    /// face has no eyes to look with, so it's always still.
    Quadrants,
}

impl Characters {
    /// Those for the terminal that the environment variables `var` reads tell
    /// of. Only the ones known to draw sextants get them: elsewhere they may
    /// be boxes.
    pub fn of_terminal(var: impl Fn(&str) -> Option<String>) -> Self {
        // tmux and screen draw for the terminal they're in, and what they say
        // of it may be that one's own.
        let is_inside_another = ["TMUX", "STY"].into_iter().any(|name| var(name).is_some());
        let program = var("TERM_PROGRAM");
        let draws_them = matches!(program.as_deref(), Some("iTerm.app" | "ghostty"))
            || var("TERM").as_deref() == Some("xterm-ghostty");
        if draws_them && !is_inside_another {
            Self::Sextants
        } else {
            Self::Quadrants
        }
    }
}

impl Shape {
    /// The shape with this number. One from a newer forged that isn't known
    /// here is one of these all the same.
    pub fn numbered(number: u8) -> Self {
        SHAPES[usize::from(number) % SHAPES.len()]
    }

    /// The face in three cells on one row.
    pub fn small(self, characters: Characters, eyes: Eyes) -> String {
        match characters {
            Characters::Sextants => [0, 2, 4]
                .map(|x| sextant([self.top, eyes.pixels(), self.feet].map(|row| pair(row, x))))
                .iter()
                .collect(),
            Characters::Quadrants => self.quadrants.into(),
        }
    }

    /// The face in six cells on two rows, the lower half of the second blank.
    /// Every terminal draws these.
    pub fn big(self, eyes: Eyes) -> [String; 2] {
        [(self.top, eyes.pixels()), (self.feet, "......")].map(|(upper, lower)| {
            (0..6)
                .map(|x| half(is_on(upper, x), is_on(lower, x)))
                .collect()
        })
    }
}

fn is_on(row: Pixels, x: usize) -> bool {
    row.as_bytes()[x] == b'#'
}

/// Two pixels of a row, from `x` on, as bits: the left one is the lower.
fn pair(row: Pixels, x: usize) -> u32 {
    u32::from(is_on(row, x)) | u32::from(is_on(row, x + 1)) << 1
}

/// The character with these three rows of two pixels.
fn sextant([top, middle, bottom]: [u32; 3]) -> char {
    match top | middle << 2 | bottom << 4 {
        // Four of the 64 are older characters, left out among the sextants.
        0 => ' ',
        0b01_01_01 => '▌',
        0b10_10_10 => '▐',
        0b11_11_11 => '█',
        bits => {
            let left_out = 1 + u32::from(bits > 0b01_01_01) + u32::from(bits > 0b10_10_10);
            char::from_u32(0x1FB00 + bits - left_out).expect("60 sextants from U+1FB00 on")
        }
    }
}

fn half(upper: bool, lower: bool) -> char {
    match (upper, lower) {
        (true, true) => '█',
        (true, false) => '▀',
        (false, true) => '▄',
        (false, false) => ' ',
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use unicode_width::UnicodeWidthStr;

    const ALL_EYES: [Eyes; 3] = [Eyes::Open, Eyes::LeftClosed, Eyes::RightClosed];

    /// The code points of the design (card #195), which were worked out apart
    /// from this code.
    #[test]
    fn each_shape_has_the_sextants_designed_for_it() {
        let designed = [
            "\u{1FB34}\u{1FB0E}\u{1FB38}",
            "\u{1FB32}\u{1FB0B}\u{1FB37}",
            "\u{1FB25}\u{1FB0B}\u{1FB19}",
            "\u{1FB23}\u{1FB39}\u{1FB18}",
            "\u{1FB25}\u{2588}\u{1FB19}",
            "\u{1FB14}\u{1FB0E}\u{1FB27}",
            "\u{1FB34}\u{1FB39}\u{1FB38}",
            "\u{1FB06}\u{1FB39}\u{1FB0A}",
            "\u{1FB24}\u{1FB0E}\u{1FB17}",
            "\u{1FB33}\u{2588}\u{1FB36}",
            "\u{1FB24}\u{1FB39}\u{1FB17}",
            "\u{1FB33}\u{1FB0B}\u{1FB36}",
        ];
        assert_eq!(
            SHAPES.map(|shape| shape.small(Characters::Sextants, Eyes::Open)),
            designed
        );
    }

    #[test]
    fn a_big_face_has_the_same_pixels_in_half_blocks() {
        let cat = Shape::numbered(3);
        assert_eq!(cat.big(Eyes::Open), ["█ ▄▄ █", " ▀▀▀▀ "]);
        assert_eq!(cat.big(Eyes::LeftClosed), ["█▄▄▄ █", " ▀▀▀▀ "]);
        assert_eq!(cat.big(Eyes::RightClosed), ["█ ▄▄▄█", " ▀▀▀▀ "]);
    }

    #[test]
    fn a_face_is_as_wide_whatever_it_does() {
        for shape in SHAPES {
            for eyes in ALL_EYES {
                for characters in [Characters::Sextants, Characters::Quadrants] {
                    assert_eq!(shape.small(characters, eyes).width(), 3, "{shape:?}");
                }
                assert_eq!(shape.big(eyes).map(|row| row.width()), [6, 6], "{shape:?}");
            }
        }
    }

    /// So bots are told apart without color.
    #[test]
    fn any_two_shapes_differ_in_at_least_four_pixels() {
        let outline = |shape: Shape| [shape.top, shape.feet].concat();
        for (n, one) in SHAPES.iter().enumerate() {
            for other in &SHAPES[n + 1..] {
                let (a, b) = (outline(*one), outline(*other));
                let differ = a.bytes().zip(b.bytes()).filter(|(a, b)| a != b).count();
                assert!(differ >= 4, "{one:?} and {other:?}");
                assert_ne!(one.quadrants, other.quadrants);
            }
        }
    }

    #[test]
    fn a_face_looks_left_and_right_two_ticks_each() {
        use Eyes::{LeftClosed, Open, RightClosed};
        let turn: Vec<Eyes> = (0..9).map(Eyes::looking).collect();
        assert_eq!(
            turn,
            [
                Open,
                Open,
                LeftClosed,
                LeftClosed,
                Open,
                Open,
                RightClosed,
                RightClosed,
                Open
            ]
        );
    }

    #[test]
    fn in_quadrants_a_face_stays_still() {
        for shape in SHAPES {
            let [open, left, right] = ALL_EYES.map(|eyes| shape.small(Characters::Quadrants, eyes));
            assert!(open == left && open == right, "{shape:?}");
        }
    }

    #[test]
    fn a_number_from_a_newer_forged_has_a_face() {
        assert_eq!(Shape::numbered(12), Shape::numbered(0));
        assert_eq!(Shape::numbered(255), Shape::numbered(3));
    }

    #[test]
    fn only_a_terminal_known_to_draw_sextants_gets_them() {
        let iterm = ("TERM_PROGRAM", "iTerm.app");
        let ghostty = ("TERM_PROGRAM", "ghostty");
        let as_ghostty = ("TERM", "xterm-ghostty");
        let common = ("TERM", "xterm-256color");
        let tmux = ("TMUX", "/private/tmp/tmux-501/default,4242,0");
        let screen = ("STY", "4242.ttys001.mac");
        let drawn = |vars: &[(&str, &str)]| {
            Characters::of_terminal(|name| {
                let var = vars.iter().find(|(known, _)| *known == name);
                var.map(|(_, value)| (*value).to_string())
            })
        };
        for vars in [&[iterm, common][..], &[ghostty, common], &[as_ghostty]] {
            assert_eq!(drawn(vars), Characters::Sextants, "{vars:?}");
        }
        for vars in [
            &[][..],
            &[common],
            &[("TERM_PROGRAM", "Apple_Terminal"), common],
            &[("TERM_PROGRAM", "something new"), common],
            &[tmux, ("TERM_PROGRAM", "tmux"), ("TERM", "tmux-256color")],
            // Its `default-terminal` can be any.
            &[tmux, ("TERM_PROGRAM", "tmux"), as_ghostty],
            // An old one leaves the `TERM_PROGRAM` of the terminal it's in.
            &[tmux, iterm, common],
            &[tmux, ghostty, as_ghostty],
            &[screen, iterm, common],
            &[screen, as_ghostty],
        ] {
            assert_eq!(drawn(vars), Characters::Quadrants, "{vars:?}");
        }
    }

    /// The twelve as they're drawn, to look at in a terminal:
    /// `cargo test -p forge --locked --lib the_faces_as_drawn -- --nocapture`.
    #[test]
    fn the_faces_as_drawn() {
        for (n, shape) in SHAPES.iter().enumerate() {
            let small = ALL_EYES.map(|eyes| shape.small(Characters::Sextants, eyes));
            let [upper, lower] = ALL_EYES
                .map(|eyes| shape.big(eyes))
                .into_iter()
                .fold([String::new(), String::new()], |[a, b], [up, low]| {
                    [format!("{a}  {up}"), format!("{b}  {low}")]
                });
            println!("{n:>2}  {}  {}{upper}", small.join("  "), shape.quadrants);
            println!("{:22}{lower}\n", "");
        }
    }
}
