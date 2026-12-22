//! How a form's parts share the rows there are.

use super::*;

#[test]
fn lists_shrink_then_the_blank_rows_go_then_the_lists_shrink_on() {
    let fit = |wants: &[usize], room| {
        let fit = Fit::of(wants, room);
        (fit.lists, fit.apart)
    };
    assert_eq!(fit(&[9, 0], 11), (vec![9, 0], true), "all of it");
    assert_eq!(fit(&[9, 0], 7), (vec![5, 0], true));
    assert_eq!(
        fit(&[9, 0], 6),
        (vec![6, 0], false),
        "its blanks went to it"
    );
    assert_eq!(fit(&[9, 0], 3), (vec![3, 0], false));
    assert_eq!(fit(&[9, 0], 1), (vec![3, 0], false), "the box scrolls");
    assert_eq!(fit(&[12, 4], 13), (vec![7, 4], true));
    assert_eq!(fit(&[12, 12], 13), (vec![6, 5], true), "the odd one first");
    assert_eq!(fit(&[2, 12], 13), (vec![2, 9], true));
}
