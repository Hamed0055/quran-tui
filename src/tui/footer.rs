use super::*;

#[derive(Clone, Copy)]
struct Button {
    code: K,
    key: &'static str,
    label: &'static str,
}
fn button(code: K, key: &'static str, label: &'static str) -> Button {
    Button { code, key, label }
}
fn shortcut(key: &'static str, label: &'static str) -> Button {
    button(
        K::Char(key.chars().next().unwrap().to_ascii_lowercase()),
        key,
        label,
    )
}
impl Button {
    fn width(&self) -> usize {
        self.key.width() + self.label.width() + 3
    }
}
impl Reader {
    fn actions(&self) -> Vec<Vec<Button>> {
        let enter = |label| button(K::Enter, "Enter", label);
        let back = button(K::Esc, "Esc", "Back");
        let prev = button(K::Left, "←", "Previous surah");
        let next = button(K::Right, "→", "Next surah");
        let pages = vec![
            button(K::PageUp, "PgUp", "Prev page"),
            button(K::PageDown, "PgDn", "Next page"),
        ];
        let pick = vec![button(K::Up, "↑", "Up"), button(K::Down, "↓", "Down")];
        match self.page {
            Read if self.focus => vec![vec![shortcut("F", "Exit focus")]],
            Read => {
                let mut nav = vec![prev, next];
                match self.seq {
                    Some(Sequence::Daily(day)) => {
                        if self.p.0 < PORTIONS[day - 1][1] {
                            nav.extend([enter("Advance"), shortcut("D", "Mark day done")])
                        } else {
                            nav.push(button(K::Enter, "D/Enter", "Mark day done"))
                        }
                        nav.push(shortcut("X", "Exit plan"))
                    }
                    Some(Sequence::Friday) => nav.extend([
                        button(K::Enter, "D/Enter", "Mark surah done"),
                        shortcut("X", "Return"),
                    ]),
                    None => {}
                }
                let mut verses = vec![shortcut("K", "Prev verse"), shortcut("J", "Next verse")];
                verses.extend(pages);
                vec![
                    nav,
                    verses,
                    vec![
                        shortcut("/", "Library"),
                        shortcut("S", "Search"),
                        shortcut("G", "Jump"),
                        shortcut(
                            "B",
                            if self.st.progress.bookmarks.contains(&key(self.p)) {
                                "Unsave"
                            } else {
                                "Save"
                            },
                        ),
                        shortcut("M", "Bookmarks"),
                    ],
                    vec![
                        shortcut("T", "Today"),
                        shortcut("P", "Plan"),
                        shortcut("V", "Friday"),
                    ],
                    vec![
                        shortcut(
                            "E",
                            if self.st.options.english {
                                "Hide English"
                            } else {
                                "English"
                            },
                        ),
                        shortcut(
                            "R",
                            if self.st.options.roman {
                                "Hide roman"
                            } else {
                                "Roman"
                            },
                        ),
                        shortcut("-", "Smaller"),
                        shortcut("+", "Larger"),
                        shortcut(
                            "A",
                            if self.st.options.adaptive() {
                                "Fix width"
                            } else {
                                "Auto width"
                            },
                        ),
                        shortcut("F", "Focus"),
                    ],
                    vec![
                        shortcut(",", "Settings"),
                        shortcut("?", "Help"),
                        shortcut("L", "Sources"),
                        shortcut("Q", "Quit"),
                    ],
                ]
            }
            Plan => vec![
                vec![
                    enter("Start"),
                    shortcut("R", "Resume"),
                    button(K::Char(' '), "Space", "Toggle done"),
                    back,
                ],
                vec![prev, next],
                pick,
                pages,
            ],
            Settings => vec![
                vec![
                    button(K::Left, "←", "Decrease"),
                    button(K::Right, "→", "Increase"),
                    shortcut("A", "Toggle auto width"),
                    shortcut("0", "Reset"),
                    back,
                ],
                pick,
            ],
            Marks => vec![
                vec![enter("Open"), shortcut("B", "Remove"), back],
                vec![shortcut("E", "Export"), shortcut("I", "Import")],
                pick,
                pages,
            ],
            Search | Library | Friday => vec![vec![enter("Open"), back], pick, pages],
            Export | Import | Jump => vec![vec![
                enter(match self.page {
                    Export => "Export",
                    Import => "Merge",
                    _ => "Go",
                }),
                back,
            ]],
            Help | Sources => vec![vec![back], pick, pages],
        }
    }
}
type Row = Vec<(usize, Button)>;
fn pack(groups: &[Vec<Button>], limit: usize) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut line = vec![];
    let mut x = 0;
    for group in groups {
        let width = group
            .iter()
            .map(|b| b.width() + 2)
            .sum::<usize>()
            .saturating_sub(2);
        if x > 0 && x + 4 + width > limit {
            rows.push(std::mem::take(&mut line));
            x = 0
        }
        let mut gap = 4;
        for b in group {
            if x > 0 && x + gap + b.width() > limit {
                rows.push(std::mem::take(&mut line));
                x = 0
            }
            if x > 0 {
                x += gap
            }
            line.push((x, *b));
            x += b.width();
            gap = 2;
        }
    }
    if !line.is_empty() {
        rows.push(line)
    }
    rows
}
impl Screen<'_> {
    // Return the number of terminal rows reserved for the action bar.
    pub(super) fn footer(&mut self, r: &Reader) -> usize {
        let groups = r.actions();
        let max = (self.h - 9).min(6);
        let mut rows = pack(&groups, self.w - 2);
        let mut show = rows.len();
        if show > max {
            let chunk = max - 1;
            let count = show.div_ceil(chunk);
            let page = r.bar_page % count;
            rows = rows.into_iter().skip(page * chunk).take(chunk).collect();
            rows.push(vec![(0, button(K::Tab, "Tab", "More controls"))]);
            show = rows.len();
        }
        for (i, row) in rows.iter().enumerate() {
            let y = self.h - show + i + 1;
            let &(last, b) = row.last().unwrap();
            let base = 1 + (self.w - last - b.width()) / 2;
            for &(offset, b) in row {
                let x = base + offset;
                let disabled = r.page == Read
                    && match b.code {
                        K::Left => r.p.0 == if r.is_friday() { 18 } else { 1 },
                        K::Right => r.p.0 == if r.is_friday() { 67 } else { 114 },
                        K::Char('k') => r.p.1 == 1,
                        K::Char('j') => r.p.1 == COUNTS[r.p.0 - 1],
                        _ => false,
                    };

                self.put(
                    y,
                    x,
                    &format!(" {} ", b.key),
                    if disabled { self.muted } else { self.accent },
                    !disabled,
                );
                self.put(
                    y,
                    x + b.key.width() + 3,
                    b.label,
                    if disabled { self.muted } else { self.ink },
                    false,
                );
            }
        }
        show
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn day_17_keyboard_and_wrapping() {
        let mut r = Reader::new(State::default(), Mode::Text);
        r.daily(17, 28);
        for w in [38, 64, 86, 120, 232] {
            let groups = r.actions();
            let rows = pack(&groups, w - 2);
            for row in rows {
                for (x, b) in row {
                    assert!(x + b.width() <= w - 2)
                }
            }
        }
        r.input(K::Left, false);
        assert_eq!(r.p, (27, 1));
        r.input(K::Enter, false);
        assert_eq!(r.p, (28, 1));
        assert!(r.st.progress.months.is_empty());
        r.input(K::Char('D'), false);
        assert!(r.st.progress.months[&r.date().1].contains(&17));
        assert!(r.seq.is_none());
        r.friday(18);
        r.input(K::Char('d'), false);
        assert_eq!(r.p, (36, 1));
        assert!(r.st.friday.contains(&18));
    }
    #[test]
    fn compact_layout_and_resize() {
        let mut r = Reader::new(State::default(), Mode::Text);
        r.daily(17, 28);
        let fonts = Fonts::new();
        let mut screen = Screen {
            out: String::new(),
            starts: vec![],
            w: 38,
            h: 12,
            cw: 8,
            ch: 16,
            mode: Mode::Text,
            fonts: &fonts,
            bg: [255; 3],
            ink: [0; 3],
            accent: [20; 3],
            muted: [40; 3],
        };
        for page in [
            Read, Plan, Friday, Jump, Settings, Library, Marks, Help, Search, Import, Export,
            Sources,
        ] {
            r.show(page);
            screen.out.clear();
            screen.draw(&mut r);
            assert_eq!(screen.h, 12);
            if page == Read {
                assert!(screen.out.contains("More controls"));
                let first = screen.out.clone();
                let mut pages = first.clone();
                for _ in 0..r.actions().iter().map(Vec::len).sum::<usize>() {
                    r.input(K::Tab, false);
                    screen.out.clear();
                    screen.draw(&mut r);
                    if screen.out == first {
                        break;
                    }
                    pages.push_str(&screen.out);
                }
                assert_eq!(screen.out, first);
                for action in r.actions().into_iter().flatten() {
                    assert!(pages.contains(action.label), "Missing {}", action.label);
                }
            }
        }
        let small = screen.column_width(0);
        screen.w = 230;
        assert!(screen.column_width(0) > small);
        assert!(screen.column_width(0) > screen.column_width(820));
    }
}
