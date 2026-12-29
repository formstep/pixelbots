//! Numbers that look random and are the same in every run, for tests that
//! try many texts.

/// Fragments that open, end or break references and markup blocks.
const PIECES: &[&str] = &[
    "#",
    "##",
    "#0",
    "#7",
    "#62",
    "#1234567890123",
    "#000000000012",
    " ",
    "\n",
    "(",
    ")",
    "run ",
    "Runs ",
    "runs",
    "*",
    "**",
    "~~",
    "`",
    "``",
    "\n```\n",
    "\n~~~~\n",
    "\n> ",
    "\\",
    "é",
    "\u{3000}",
    "-",
    "_",
    "a",
    "9",
    "\n- ",
    "\n1. ",
    "\n- 1. ",
    "\t",
    "    ",
    "<!--",
    "\\<!--",
    "\\\\<!--",
    "<a title=\"",
    "</a ",
    "<!a ",
    "<?a ",
    "<a `>` ",
    "\">",
    "-->",
    "\n| ",
    " |\n|---|\n",
    "\n[a]: /url ",
    "\n[^a]: note ",
];

/// Messages used on both sides of the chat/drawing boundary.
///
/// Keep the pieces here so the drawing and daemon comparisons exercise the same
/// random texts, including lists, tabs, comments and deep indentation.
pub fn card_texts() -> impl Iterator<Item = String> {
    let fixed = [
        "~~~sh | log\n---|---\n@qa #62\n~~~\n@lead #63",
        "| A |\n|---|\n> | `x @qa #62` | @lead #63",
        "| A |\n|---|\n> | A | B |\n> |---|---|\n> | `x @qa #62` | @lead #63 |",
        "| ` @qa #62` |",
        "[a]: /url ` @qa #62`",
        "[^a]: note ` @qa #62`",
        "> | ` @qa #62` |",
        "    | ` @qa #62` |\n    |---|",
        "| ` @qa #62` |\n|---|",
        "| heading |\n|---|\n| ` @qa #62` |",
        "- item\n  | ` @qa #62` |\n  |---|",
        "| ` @qa #62` |\n|---|---|",
        "| heading |\n|---|\n| <!-- ` @qa #62` --> |",
        "| heading |\n|---|\n| <!-- | ` @qa #62` | --> |",
        "| ` @qa #62 | x` |\n|:---:|\n| `#7` |",
        "| escaped \\| ` @qa #62` |\n|---:|",
        "| ` @qa #62` |\n|-x-|",
        "> | ` @qa #62` |\n> |---|",
        "| heading |\n|---|\n    | ` @qa #62` |",
        "| heading |\n|---|\n| [a]: /url ` @qa #62` |",
        "| heading |\n|---|\n| <!--\n` @qa #62` -->",
        "1. item\n  <!--\n-->\n    > ```\n    > @qa #62\n@after",
        "1. item\n  <!--\nordinary\n  -->\n    > ```\n    > @qa #62\n@after",
        "1. item\n  <!--\n\n  -->\n    > ```\n    > @qa #62\n@after",
        "1. item\n  <!--\n- item\n  -->\n    > ```\n    > @qa #62\n@after",
        "1. item\n    > ```\n> ordinary\n    > @qa #62\n@after",
        "1. item\n    > ```\n> ```\n    > ```\n    > @qa #62\n@after",
        "<!--\n| --> <!-- `@qa #62` -->",
        "<!--\n| --> <!-- ` @qa #62` -->",
        "1. item\n> ordinary\n    > ```\n    > @qa #62\n@after",
        "- [ ] item\n      > ```\n      > @qa #62\n@after",
        "| <!--\n`@qa #62`\n-->",
        "> | <!--\n`@qa #62`\n-->",
        "[a]: /url <!--\n`@qa #62`\n-->",
        "[^a]: note <!--\n`@qa #62`\n-->",
        "1. item\n> ```\n> code\n> ```\n    > ```\n    > @qa #62\n@after",
        "- [x] item\n      > ```\n      > @qa #62\n@after",
        "- [X] item\n      > ```\n      > @qa #62\n@after",
        "- ```sh\n#62\n  ```\n#63",
        "1. ```sh\n#62\n   ```\n#63",
        "- 1. ~~~\n#62",
        "    > ```\n#62",
        "\t> ```\n#62",
        "1. item\n    > ```\n    > #62\n#63",
        "<!--\n```\n-->\n#62",
        "<!-- `#62` -->\n#63",
        "<!--\n--><!-- `#62` -->\n#63",
        "x <!--\n```\n#62\n-->\n#63",
        "# title <!--\n`#62` -->\n#63",
        "@developer take it\n```log\n#7\nfrom projects · #61",
        "#62 then (#7), #61. and #62 again",
        "page#62 #62abc #62-x #62_x #62# ##62 &#62; # 62 #all # #",
        "#0 #1234567890123 #123456789012",
        "run #5 Runs  #6 (run\n#7) overrun #8 run: #9 rerun #10 run#11",
        "é #62, ünï #63\t#64\n#65!",
        "#1 #2 #3 #4 #5 #6 #7",
        "**#62, r/x**: *#63* a*#64 run **#65** **run** #66 * #67",
        "_#62_ ~~#63~~ __#64__x _run_ #65 a_#66_ #67_",
        "`a #62` #63 ``b ` #64`` ` #65\n````\n```\n#66\n```\n````\n#67\n~~~\n#68",
        "> ```\n> #62\n#63\n> > ~~~\n> #64\n>\t>\t```\n#65",
        "x.#62 \"#63\" [#64] (#65)",
    ];
    let mut next = numbers(7);
    let made = std::iter::repeat_with(move || {
        let pieces = 1 + next(12);
        (0..pieces).map(|_| PIECES[next(PIECES.len())]).collect()
    });
    let sparse = format!(
        "| ` @qa #62` {} |\n|-|{}",
        "a".repeat(1_000),
        "\n|b|".repeat(300)
    );
    let sparse_lists = ["\n|b|", "\n  |b|"].map(|row| {
        format!(
            "1. item\n  | {} |\n  |-|{}\n    > ```\n    > @qa #62\n@after",
            "a".repeat(1_000),
            row.repeat(300),
        )
    });
    let escaped_comments = (0..=4).flat_map(|slashes| {
        [
            ("", ""),
            ("words ", ""),
            ("| ", " |\n|---|"),
            ("| heading |\n|---|\n| ", " |"),
        ]
        .map(|(before, after)| {
            format!("{before}{}<!-- ` @qa #62` -->{after}", "\\".repeat(slashes))
        })
    });
    fixed
        .map(String::from)
        .into_iter()
        .chain([sparse])
        .chain(sparse_lists)
        .chain(escaped_comments)
        .chain(tag_texts())
        .chain(made.take(20_000))
}

/// Tags and comments in prose and parsed cells use the same inline rules.
fn tag_texts() -> impl Iterator<Item = String> {
    [
        "<a title=\"<!--\"> ` @qa #62` -->",
        "</a title=\"<!--\"> ` @qa #62` -->",
        "<!a title=\"<!--\"> ` @qa #62` -->",
        "<?a title=\"<!--\"> ` @qa #62` -->",
        "<a `>` title=\"<!--\"> ` @qa #62` -->",
        "<a title=\"x\"> <!-- ` @qa #62` -->",
        "\\<a title=\"<!--\"> ` @qa #62` -->",
        "< <!-- ` @qa #62` -->",
    ]
    .into_iter()
    .flat_map(|words| {
        [("", ""), ("| ", " |\n|---|")].map(|(before, after)| format!("{before}{words}{after}"))
    })
}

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
