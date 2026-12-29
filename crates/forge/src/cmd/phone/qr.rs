//! A QR code drawn in the terminal, two modules to a character.

use qrcode::{Color, EcLevel, QrCode};

/// Around the code, in modules, so that a camera finds its edge.
const MARGIN: usize = 2;
/// Black on white whatever the terminal's own colors are: many cameras
/// don't read a code whose dark and light are swapped.
const BLACK_ON_WHITE: &str = "\u{1b}[38;5;16;48;5;231m";
const RESET: &str = "\u{1b}[0m";

/// `text` as a QR code's lines. `None` if they don't fit in a terminal of so
/// many columns and rows.
pub fn lines(text: &str, (columns, rows): (u16, u16)) -> Option<Vec<String>> {
    let code = QrCode::with_error_correction_level(text, EcLevel::L).ok()?;
    let side = code.width() + 2 * MARGIN;
    if side > usize::from(columns) || side.div_ceil(2) > usize::from(rows) {
        return None;
    }
    let is_dark = |x: usize, y: usize| {
        let inside = MARGIN..MARGIN + code.width();
        inside.contains(&x) && inside.contains(&y) && code[(x - MARGIN, y - MARGIN)] == Color::Dark
    };
    let line = |y: usize| {
        let halves = (0..side).map(|x| match (is_dark(x, y), is_dark(x, y + 1)) {
            (true, true) => '█',
            (true, false) => '▀',
            (false, true) => '▄',
            (false, false) => ' ',
        });
        format!("{BLACK_ON_WHITE}{}{RESET}", halves.collect::<String>())
    };
    Some((0..side).step_by(2).map(line).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pairing code whose relay's address has `length` characters.
    fn code(length: usize) -> String {
        let bytes = 65 + length;
        format!("FORGE1:{}", "A".repeat((bytes * 8).div_ceil(5)))
    }

    /// The sizes docs/spec-relay.md §4.4 gives.
    #[test]
    fn a_code_is_drawn_where_it_fits_and_nowhere_else() {
        for (address, columns, rows) in [(40, 45, 23), (100, 53, 27)] {
            let text = code(address);
            let drawn = lines(&text, (columns, rows)).expect("it fits");
            assert_eq!(drawn.len(), usize::from(rows));
            assert_eq!(lines(&text, (columns - 1, rows)), None);
            assert_eq!(lines(&text, (columns, rows - 1)), None);
        }
    }

    /// Read back what's drawn: every module where the code has it, and
    /// nothing in the margin.
    #[test]
    fn whats_drawn_is_the_code() {
        let text = code(40);
        let code = QrCode::with_error_correction_level(&text, EcLevel::L).expect("a code");
        let drawn = lines(&text, (80, 50)).expect("it fits");
        let mut dark = Vec::new();
        for (row, line) in drawn.iter().enumerate() {
            let line = line.strip_prefix(BLACK_ON_WHITE).expect("its colors");
            let line = line.strip_suffix(RESET).expect("and no further");
            assert_eq!(line.chars().count(), 45);
            for (x, c) in line.chars().enumerate() {
                let (upper, lower) = match c {
                    '█' => (true, true),
                    '▀' => (true, false),
                    '▄' => (false, true),
                    ' ' => (false, false),
                    c => panic!("{c:?} is no module"),
                };
                dark.extend(upper.then_some((x, 2 * row)));
                dark.extend(lower.then_some((x, 2 * row + 1)));
            }
        }
        dark.sort_by_key(|(x, y)| (*y, *x));
        let side = code.width();
        let modules = (0..side).flat_map(|y| (0..side).map(move |x| (x, y)));
        let expected = modules.filter(|at| code[*at] == Color::Dark);
        let expected: Vec<_> = expected.map(|(x, y)| (x + 2, y + 2)).collect();
        assert_eq!(dark, expected);
    }
}
