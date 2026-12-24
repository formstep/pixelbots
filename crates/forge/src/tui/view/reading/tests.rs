use super::*;

fn rows(what: &str, count: usize) -> Vec<Row> {
    let t = Theme::plain();
    let row = |n| Row::text(0, format!("{what}-{n}"), t.text);
    (0..count).map(row).collect()
}

fn whole(top: usize, recent: usize) -> Whole {
    Whole::new(rows("top", top), rows("recent", recent))
}

/// The words of each row of it in `height` rows, read on to row `from`.
fn shown(top: usize, recent: usize, height: usize, from: usize) -> Vec<String> {
    let drawn = whole(top, recent).rows(from, (40, height), &Theme::plain());
    let words = |row: &Row| row.line.spans.iter().map(|s| s.content.as_ref()).collect();
    drawn.iter().map(words).collect()
}

/// Paged through from its top, every row of it shows, however little room
/// there is, and paged back it's at its top again.
#[test]
fn every_row_shows_on_the_way_to_the_end() {
    for (top, recent) in [(1, 0), (6, 0), (30, 0), (3, 12), (30, 12), (12, 1)] {
        for height in 3..=45 {
            let mut from = 0;
            let mut seen = Vec::new();
            for _ in 0..60 {
                let drawn = shown(top, recent, height, from);
                assert!(drawn.len() <= height, "{top} {recent} in {height}");
                seen.extend(drawn);
                from = whole(top, recent).reading(height, from).next_page();
            }
            let all = (0..top).map(|n| format!("top-{n}"));
            for row in all.chain((0..recent).map(|n| format!("recent-{n}"))) {
                assert!(seen.contains(&row), "{row} of {top} {recent} in {height}");
            }
            for _ in 0..60 {
                from = whole(top, recent).reading(height, from).page_back();
            }
            assert_eq!(from, 0, "{top} {recent} in {height}");
        }
    }
}

/// What it says is above and below, with what shows, is all there is, however
/// its rows are parted.
#[test]
fn the_rows_that_are_cut_are_counted() {
    let count = |row: &str, words: &str| -> usize {
        let count = row.strip_prefix("… ").and_then(|r| r.strip_suffix(words));
        count.map_or(0, |n| n.parse().expect("a number"))
    };
    for (top, recent) in [(30, 0), (3, 12), (30, 12), (12, 1), (5, 5)] {
        for (height, from) in (3..=45).flat_map(|h| (0..45).map(move |from| (h, from))) {
            let drawn = shown(top, recent, height, from);
            let above: usize = drawn.iter().map(|r| count(r, " lines above · pgup")).sum();
            let below: usize = drawn.iter().map(|r| count(r, " more lines · pgdn")).sum();
            let rows = drawn.iter().filter(|r| !r.starts_with('…')).count();
            let all = above + rows + below;
            assert_eq!(all, top + recent, "{from} in {height}: {drawn:?}");
        }
    }
}

/// What last happened stays in view under a top that's cut, with its heading.
#[test]
fn what_last_happened_shows_before_you_read_on() {
    let drawn = shown(30, 12, 10, 0);
    assert_eq!(drawn[5], "top-5");
    assert_eq!(drawn[6], "… 33 more lines · pgdn");
    assert_eq!(drawn[7..], ["recent-0", "recent-1", "recent-2"]);
}

/// Under a top that shows whole, what last happened says that it's cut.
#[test]
fn a_cut_history_says_how_much_more_there_is() {
    let drawn = shown(3, 12, 10, 0);
    assert_eq!(drawn[2..4], ["top-2", "recent-0"]);
    assert_eq!(drawn[8..], ["recent-5", "… 6 more lines · pgdn"]);
}

#[test]
fn what_fits_is_never_scrolled() {
    let reading = whole(5, 5).reading(10, 0);
    assert!(reading.fits());
    assert_eq!((reading.next_page(), reading.moved(3)), (0, 0));
    assert!(!whole(5, 6).reading(10, 0).fits());
}

/// The row that says a single row is above would only take its place.
#[test]
fn back_near_the_top_goes_to_the_top() {
    let whole = whole(30, 0);
    assert_eq!(whole.reading(10, 4).moved(-3), 0);
    assert_eq!(whole.reading(10, 5).moved(-3), 2);
}
