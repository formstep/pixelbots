//! The sketches of docs/design/sidebar-screens.md, read from it, so that
//! none is copied here and gets old: each page at every size it's drawn in.

const SCREENS: &str = include_str!("../../../../../../../docs/design/sidebar-screens.md");

/// The cells of the sidebar, which its line comes after.
const SIDEBAR: usize = 29;

/// The face each bot has in the sketches, and the spark it has until card
/// #195.
const FACES: [(&str, &str); 6] = [
    ("▟█▙", " ✹ "),
    ("▙█▟", " ✢ "),
    ("▚█▞", " ✤ "),
    ("▛█▜", " ❋ "),
    ("▜█▛", " ✽ "),
    ("▛▀▜", " ✺ "),
];
/// The big face of a bot's page, in two rows, and its spark.
const BIG_FACE: [(&str, &str); 2] = [("█ ▄▄ █", "  ✢   "), (" ▀▀▀▀ ", "      ")];
/// The cursor, which the terminal draws.
const CURSOR: &str = "▏";

/// The views of a bot's page that are drawn and not built yet, each a card
/// of its own.
const TO_COME: &str = "instructions   permissions   skills   ";
/// The header of a bot's page as it is without them where there's no
/// sidebar: it has room for more words.
const UNTIL_THEN: [((u16, u16), [&str; 2]); 2] = [
    (
        (60, 20),
        [
            "   developer   work  memory                ◆ 3 waiting ^o",
            "───────────────━━━━─────────────────────────────────────────",
        ],
    ),
    (
        (80, 24),
        [
            "   developer   work  memory                                    ◆ 3 waiting ^o",
            "───────────────━━━━─────────────────────────────────────────────────────────────",
        ],
    ),
];

/// What's drawn of a page at one size.
pub struct Sketch {
    /// The page's name: its heading's words.
    pub page: &'static str,
    pub size: (u16, u16),
    /// Its rows from the top, whole or right of the sidebar.
    pub rows: Vec<String>,
    /// Whether it has only what's right of the sidebar, and not the footer.
    beside: bool,
}

impl Sketch {
    /// The rows of a `shown` screen that this has a drawing of.
    pub fn of<'a>(&self, shown: &'a [String]) -> Vec<&'a str> {
        let whole = shown.iter().map(String::as_str);
        if !self.beside {
            return whole.collect();
        }
        let right = |row: &'a str| {
            let from = row.char_indices().nth(SIDEBAR).map(|(at, _)| at);
            &row[from.unwrap_or(row.len())..]
        };
        // The footer goes on under it as at 120.
        whole.take(shown.len() - 2).map(right).collect()
    }
}

/// Every sketch of a page, in the document's order.
pub fn all() -> Vec<Sketch> {
    let mut all: Vec<Sketch> = Vec::new();
    let mut page = "";
    let mut lines = SCREENS.lines();
    let mut head = None;
    while let Some(line) = lines.next() {
        if let Some(heading) = line.strip_prefix("## ") {
            // Only the numbered parts draw a page.
            page = heading.split_once(". ").map_or("", |(_, name)| name);
            head = None;
        } else if page.is_empty() {
        } else if let Some(size) = size_of(line) {
            head = Some((size, line));
        } else if line == "```" {
            let drawn: Vec<&str> = lines.by_ref().take_while(|line| *line != "```").collect();
            let Some((size, head)) = head.take() else {
                continue;
            };
            let beside = drawn[0].starts_with('│') || drawn[0].starts_with('├');
            let mut rows = expanded(&drawn, beside, size.0);
            if head.contains("rows at 120") {
                // Its page is drawn at 120; this has what follows on it.
                let before = all.last().expect("the page at 120");
                rows = on_from(before, rows, size.1);
            }
            if page == "A bot's work" {
                rows[0] = rows[0].replace(TO_COME, "");
                if let Some((_, header)) = UNTIL_THEN.iter().find(|(at, _)| *at == size) {
                    rows.splice(..2, header.map(String::from));
                }
            }
            all.push(Sketch {
                page,
                size,
                rows,
                beside,
            });
        }
    }
    all
}

/// The size a sketch's line over it starts with: `60×20`.
fn size_of(line: &str) -> Option<(u16, u16)> {
    let (width, rest) = line.split_once('×')?;
    let height: String = rest.chars().take_while(char::is_ascii_digit).collect();
    Some((width.parse().ok()?, height.parse().ok()?))
}

/// The rows as Forge draws them until each bot has its face, those blank
/// that a row in brackets counts.
fn expanded(drawn: &[&str], beside: bool, width: u16) -> Vec<String> {
    let blank = match (beside, width >= 110) {
        (true, _) => "│".to_string(),
        (false, true) => format!("{}│", " ".repeat(SIDEBAR)),
        (false, false) => String::new(),
    };
    let mut rows = Vec::new();
    for row in drawn {
        let counted = row.strip_prefix('[').and_then(|row| {
            let (count, _) = row.split_once(" blank rows]")?;
            count.parse::<usize>().ok()
        });
        match counted {
            Some(count) => rows.extend(vec![blank.clone(); count]),
            None => rows.push(built(row)),
        }
    }
    rows
}

fn built(row: &str) -> String {
    let faces = FACES.into_iter().chain(BIG_FACE);
    let row = faces.fold(row.to_string(), |row, (face, spark)| {
        row.replace(face, spark)
    });
    row.replace(CURSOR, "").trim_end().to_string()
}

/// The page of `before` right of the sidebar, down to its prompt, then blank
/// rows and `rows` at the foot of a terminal `height` tall.
fn on_from(before: &Sketch, rows: Vec<String>, height: u16) -> Vec<String> {
    let right = |row: &String| row.chars().skip(SIDEBAR).collect::<String>();
    let page = before.rows.iter().map(right);
    let mut all: Vec<_> = page.take_while(|row| !row.starts_with('├')).collect();
    all.resize(usize::from(height) - 2 - rows.len(), "│".into());
    all.extend(rows);
    all
}
