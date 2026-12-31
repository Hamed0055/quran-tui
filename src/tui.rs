mod columns;
mod footer;
mod frame;
use super::*;
use crate::render::{self, Color, Fonts};
use crossterm::{
    cursor,
    event::{self, Event, KeyCode as K, KeyModifiers as Mod},
    execute, terminal as term,
};
use std::{fmt::Write as _, time::Duration};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

#[derive(PartialEq, Eq, Clone, Copy, Debug)]
enum Page {
    Read,
    Library,
    Search,
    Jump,
    Marks,
    Export,
    Import,
    Plan,
    Friday,
    Settings,
    Help,
    Sources,
}
use Page::*;
#[derive(Clone, Copy)]
enum Sequence {
    Daily(usize),
    Friday,
}
struct Reader {
    st: State,
    p: Place,
    seq: Option<Sequence>,
    suspended: Option<Sequence>,
    month: String,
    page: Page,
    q: String,
    hits: Vec<(u8, u16, u8)>,
    query: String,
    sel: usize,
    sub: usize,
    notice: String,
    focus: bool,
    // The viewport and its continuation offset are independent of the selected verse.
    top: usize,
    backfill: bool,
    last_visible: usize,
    offset: usize,
    next: Option<(Place, usize)>,
    history: Vec<(Place, usize)>,
    mode: Mode,
    bar_page: usize,
    visible: usize,
    first: usize,
}
impl Reader {
    fn new(st: State, mode: Mode) -> Self {
        let p = st.place;
        Self {
            st,
            p,
            mode,
            seq: None,
            suspended: None,
            month: String::new(),
            page: Read,
            q: String::new(),
            hits: vec![],
            query: String::new(),
            sel: 0,
            sub: 0,
            notice: String::new(),
            focus: false,
            top: p.1,
            backfill: false,
            last_visible: p.1,
            offset: 0,
            next: None,
            history: vec![],
            bar_page: 0,
            visible: 1,
            first: 0,
        }
    }
    fn date(&self) -> (usize, String, String) {
        hijri(self.st.options.offset)
    }
    fn is_friday(&self) -> bool {
        matches!(self.seq, Some(Sequence::Friday))
    }
    fn go(&mut self, p: Place) {
        if !valid(p) {
            return;
        }
        if self.is_friday() && !FRIDAY.contains(&p.0) {
            self.seq = self.suspended.take()
        }
        if let Some(Sequence::Daily(day)) = self.seq {
            if daily_index(day, p).is_none() {
                self.seq = None
            }
        }
        self.p = p;
        self.page = Read;
        self.reset_view();
        self.record_place();
    }
    fn record_place(&mut self) {
        if self.is_friday() {
            return;
        }
        self.st.place = self.p;
        let Some(Sequence::Daily(day)) = self.seq else {
            self.st.active_day = None;
            return;
        };
        if self.st.plan_month != self.month {
            self.st.plan_positions.clear();
            self.st.plan_month.clone_from(&self.month);
        }
        self.st.active_day = Some(day);
        self.st.plan_positions.insert(day, self.p);
        if daily_index(day, self.p) == Some(daily_total(day)) {
            self.complete();
        }
    }
    fn daily(&mut self, d: usize, s: usize) {
        self.open_day(d, (s, 1))
    }
    fn open_day(&mut self, day: usize, place: Place) {
        self.suspended = None;
        self.seq = Some(Sequence::Daily(day));
        self.month = self.date().1;
        self.go(place)
    }
    fn friday(&mut self, s: usize) {
        if !self.is_friday() {
            self.suspended = self.seq
        }
        self.seq = Some(Sequence::Friday);
        self.go((s, 1))
    }
    fn stop(&mut self) {
        if self.is_friday() {
            self.seq = self.suspended.take();
            self.go(self.st.place)
        } else {
            self.seq = None;
            self.st.active_day = None;
        }
    }
    fn step(&mut self, n: isize) {
        let s = self.p.0;
        let next = if self.is_friday() {
            let i = FRIDAY.iter().position(|&v| v == s).unwrap();
            FRIDAY.get(i.wrapping_add_signed(n)).copied().unwrap_or(0)
        } else if let Some(Sequence::Daily(day)) = self.seq {
            let [lo, hi] = PORTIONS[day - 1];
            match (s, n) {
                (1, 1) => lo,
                (1, -1) => return,
                (_, -1) if s == lo => 1,
                (_, 1) if s == hi => return,
                _ => s.wrapping_add_signed(n),
            }
        } else {
            s.wrapping_add_signed(n)
        };
        self.go((next, 1))
    }
    fn advance(&mut self) {
        match self.seq {
            Some(Sequence::Friday) => self.complete(),
            Some(Sequence::Daily(day)) if self.p.0 == PORTIONS[day - 1][1] => self.complete(),
            _ => self.step(1),
        }
    }
    fn complete(&mut self) {
        match self.seq {
            Some(Sequence::Friday) => {
                self.st.refresh();
                self.st.friday.insert(self.p.0);
                if let Some(&s) = FRIDAY
                    .iter()
                    .cycle()
                    .skip_while(|&&s| s != self.p.0)
                    .take(3)
                    .find(|s| !self.st.friday.contains(s))
                {
                    self.go((s, 1))
                } else {
                    self.stop();
                    self.notice = "Friday complete. Regular place restored.".into()
                }
            }
            Some(Sequence::Daily(day)) => {
                if self.month == self.date().1 {
                    let days = self
                        .st
                        .progress
                        .months
                        .entry(self.month.clone())
                        .or_default();
                    days.insert(day);
                    let total = daily_total(day);
                    self.notice = format!(
                        "Day {day} complete   {}/30 days   {total}-{total}   {}",
                        days.len(),
                        portion(day)
                    )
                } else {
                    self.notice = "Month changed. No day marked.".into()
                }
                self.seq = None;
                self.st.active_day = None;
            }
            None => {}
        }
    }
    fn mark(&mut self, p: Place) {
        let k = key(p);
        let removed = self.st.progress.bookmarks.remove(&k);
        if !removed {
            self.st.progress.bookmarks.insert(k.clone());
        }
        self.notice = format!("{} {k}", if removed { "Removed" } else { "Saved" });
    }
    fn show(&mut self, page: Page) {
        self.bar_page = 0;
        self.page = page;
        self.sel = 0;
        self.sub = 0;
        self.q.clear();
        self.notice.clear();
        if page == Plan {
            self.sel = self.date().0 - 1
        }
        self.filter();
        if page == Library {
            self.sel = self.p.0 - 1
        }
    }
    fn filter(&mut self) {
        self.sel = if self.page == Plan { self.sel } else { 0 };
        self.hits.clear();
        self.query.clear();
        match self.page {
            Library => {
                let q = fold(&self.q).replace(' ', "");
                self.hits.extend(
                    (1..=114)
                        .filter(|&s| {
                            q.parse() == Ok(s)
                                || [NAMES[s - 1], arabic(s)]
                                    .iter()
                                    .any(|v| fold(v).replace(' ', "").contains(&q))
                        })
                        .map(|s| (s as u8, 1, 0)),
                )
            }
            Search => {
                self.query = fold(&self.q);
                if !self.query.is_empty() {
                    self.hits
                        .extend(search(&self.query).map(|((s, a), k)| (s as u8, a as u16, k as u8)))
                }
            }
            Marks => {
                self.hits.extend(
                    self.st
                        .progress
                        .bookmarks
                        .iter()
                        .filter_map(|k| parse_key(k).map(|(s, a)| (s as u8, a as u16, 0))),
                );
                self.hits.sort_unstable()
            }
            _ => (),
        }
    }
    fn count(&self) -> usize {
        match self.page {
            Plan => 30,
            Friday => 3,
            Settings => 10,
            Help => HELP_LINES.len(),
            Sources => NOTICES.lines().count(),
            _ => self.hits.len(),
        }
    }
    fn toggle_width(&mut self) {
        self.reset_view();
        let o = &mut self.st.options;
        o.auto_width = Some(!o.adaptive());
        self.notice = if o.adaptive() {
            "Automatic column width".into()
        } else {
            format!("Fixed column width: {} px", o.width)
        };
    }
    fn adjust(&mut self, d: i32) {
        self.reset_view();
        let o = &mut self.st.options;
        match self.sel {
            0 => o.theme = (o.theme as i32 + d).rem_euclid(3) as u32,
            1 => o.font = (o.font as i32 + d).rem_euclid(8) as u32,
            2 => o.size = (o.size + d).clamp(19, 46),
            3 => o.spacing = (o.spacing + 0.05 * d as f64).clamp(1.5, 2.8),
            4 => {
                o.auto_width = Some(false);
                o.width = (o.width + d * 20).clamp(560, 1400);
            }
            5 => o.system = !o.system,
            6 => o.en_size = (o.en_size + d).clamp(12, 22),
            7 => o.flow = !o.flow,
            8 => o.offset = (o.offset + d).clamp(-2, 2),
            _ => {
                self.mode = match self.mode {
                    Mode::Kitty => Mode::Sixel,
                    Mode::Sixel => Mode::Text,
                    Mode::Text => Mode::Kitty,
                }
            }
        }
    }
    fn accept(&mut self) {
        match self.page {
            Library | Search | Marks => {
                if let Some(&(s, a, _)) = self.hits.get(self.sel) {
                    let p = (s as usize, a as usize);
                    self.go(p)
                }
            }
            Jump => {
                if let Some(p) = jump(&self.q, self.p.0) {
                    self.go(p)
                } else {
                    self.notice = "Invalid verse. Try 2:255".into()
                }
            }
            Export | Import => match backup(&mut self.st, &self.q, self.page == Export) {
                Ok(s) => {
                    self.show(Marks);
                    self.notice = s
                }
                Err(e) => self.notice = e.to_string(),
            },
            Friday => self.friday(FRIDAY[self.sel]),
            Plan => self.daily(
                self.sel + 1,
                daily_surahs(self.sel + 1).nth(self.sub).unwrap(),
            ),
            Settings => self.adjust(1),
            Read => self.advance(),
            _ => self.page = Read,
        }
    }
    fn reset_view(&mut self) {
        self.offset = 0;
        self.backfill = false;
        self.top = self.p.1;
        self.last_visible = self.top;
        self.history.clear();
        self.next = None;
    }
    fn select_verse(&mut self, n: usize) {
        if !(1..=COUNTS[self.p.0 - 1]).contains(&n) {
            if let Some(Sequence::Daily(day)) = self.seq {
                if n == 0 && self.p.0 != 1 {
                    let prev = if self.p.0 == PORTIONS[day - 1][0] {
                        1
                    } else {
                        self.p.0 - 1
                    };
                    self.go((prev, COUNTS[prev - 1]));
                } else if n > 0 {
                    self.step(1);
                }
            }
            return;
        }
        if n > self.last_visible {
            self.history.push(((self.p.0, self.top), self.offset));
            self.top = n;
            self.offset = 0;
        } else if n < self.top {
            // Return to the preceding page when stepping back across a boundary.
            while self.history.last().is_some_and(|(p, _)| p.1 > n) {
                self.history.pop();
            }
            if let Some((p, offset)) = self.history.pop() {
                self.top = p.1;
                self.offset = offset;
            } else {
                self.backfill = true;
                self.top = n;
                self.offset = 0;
            }
        }
        self.p.1 = n;
        self.record_place();
    }
    fn scroll(&mut self, forward: bool) {
        if forward {
            if let Some((p, offset)) = self.next {
                self.history.push(((self.p.0, self.top), self.offset));
                self.p = p;
                self.offset = offset
            } else {
                if matches!(self.seq, Some(Sequence::Daily(_))) {
                    let end = COUNTS[self.p.0 - 1];
                    self.select_verse(if self.p.1 == end { end + 1 } else { end });
                }
                return;
            }
        } else if let Some((p, offset)) = self.history.pop() {
            self.p = p;
            self.offset = offset
        } else {
            self.go((self.p.0, self.top - 1))
        }
        self.top = self.p.1;
        self.last_visible = self.top;
        self.record_place();
    }
    fn input(&mut self, k: K, ctrl: bool) -> bool {
        self.notice.clear();
        if k == K::Tab {
            self.bar_page = self.bar_page.wrapping_add(1);
            return true;
        }
        if ctrl && k == K::Char('c') {
            return false;
        }
        if k == K::Esc {
            if self.page == Read {
                self.focus = false
            } else {
                self.show(Read)
            }
            return true;
        }
        if self.page == Read {
            let k = if let K::Char(c) = k {
                K::Char(c.to_ascii_lowercase())
            } else {
                k
            };
            let (s, a) = self.p;
            match k {
                K::Char('q') => return false,
                K::Char('k') if ctrl => self.show(Jump),
                K::Char('j') | K::Down => self.select_verse(a + 1),
                K::Char('k') | K::Up => self.select_verse(a - 1),
                K::Home => self.go((s, 1)),
                K::End => self.go((s, COUNTS[s - 1])),
                K::Char(' ') | K::PageDown => self.scroll(true),
                K::PageUp | K::Backspace => self.scroll(false),
                K::Left | K::Char('[') => self.step(-1),
                K::Right | K::Char(']') => self.step(1),
                K::Char('s') => self.show(Search),
                K::Char('/') => self.show(Library),
                K::Char('g') => self.show(Jump),
                K::Char('b') => self.mark(self.p),
                K::Char('m') => self.show(Marks),
                K::Char('e') => {
                    self.st.options.english = !self.st.options.english;
                    self.reset_view();
                }
                K::Char('r') => {
                    self.st.options.roman = !self.st.options.roman;
                    self.reset_view();
                }
                K::Char('f') => {
                    self.focus = !self.focus;
                    self.reset_view();
                }
                K::Char('a') => self.toggle_width(),
                K::Char('p') => self.show(Plan),
                K::Char('t') => {
                    let d = self.date().0;
                    self.daily(d, 1)
                }
                K::Char('v') => self.show(Friday),
                K::Char('x') => self.stop(),
                K::Char('d') if self.seq.is_some() => self.complete(),
                K::Enter => self.advance(),
                K::Char(',') => self.show(Settings),
                K::Char('?') => self.show(Help),
                K::Char('l') => self.show(Sources),
                K::Char('+') | K::Char('=') => {
                    self.sel = 2;
                    self.adjust(1)
                }
                K::Char('-') => {
                    self.sel = 2;
                    self.adjust(-1)
                }
                _ => {}
            }
            return true;
        }
        let typing = matches!(self.page, Library | Search | Jump | Export | Import);
        let last = self.count().saturating_sub(1);
        let page = self.visible.max(1);
        match k {
            K::Enter => self.accept(),
            K::Char(c) if typing && !ctrl => {
                if self.q.len() < 4096 && !c.is_control() {
                    self.q.push(c);
                    self.filter()
                }
            }
            K::Backspace if typing => {
                self.q.pop();
                self.filter()
            }
            K::Char('u') if ctrl => {
                self.q.clear();
                self.filter()
            }
            K::Down | K::Char('j') => {
                self.sel = (self.sel + 1).min(last);
                self.sub = 0
            }
            K::Up | K::Char('k') => {
                self.sel = self.sel.saturating_sub(1);
                self.sub = 0
            }
            K::Home => {
                self.sel = 0;
                self.sub = 0
            }
            K::End => {
                self.sel = last;
                self.sub = 0
            }
            K::PageDown => {
                self.sel = (self.sel + page).min(last);
                self.sub = 0
            }
            K::PageUp => {
                self.sel = self.sel.saturating_sub(page);
                self.sub = 0
            }
            K::Char('q') => self.show(Read),
            K::Char('e') if self.page == Marks => self.show(Export),
            K::Char('i') if self.page == Marks => self.show(Import),
            K::Char('b') | K::Delete if self.page == Marks => {
                if let Some(&(s, a, _)) = self.hits.get(self.sel) {
                    let p = (s as usize, a as usize);
                    self.mark(p);
                    self.filter()
                }
            }
            K::Char('r' | 'R') if self.page == Plan => {
                let day = self.sel + 1;
                let saved = self.st.plan_positions.get(&day).copied().filter(|&p| {
                    self.st.plan_month == self.date().1 && daily_index(day, p).is_some()
                });
                self.open_day(day, saved.unwrap_or((1, 1)));
            }
            K::Char(' ') if self.page == Plan => {
                let month = self.date().1;
                let days = self.st.progress.months.entry(month).or_default();
                let day = self.sel + 1;
                let status = if days.remove(&day) {
                    self.st.plan_positions.remove(&day);
                    "reopened"
                } else {
                    days.insert(day);
                    "complete"
                };
                self.notice = format!("Day {day} {status}   {}/30 days", days.len());
            }
            K::Left | K::Right if self.page == Plan => {
                let [a, b] = PORTIONS[self.sel];
                self.sub = if k == K::Left {
                    self.sub.saturating_sub(1)
                } else {
                    (self.sub + 1).min(b - a + 1)
                }
            }
            K::Left | K::Right if self.page == Settings => {
                self.adjust(if k == K::Left { -1 } else { 1 })
            }
            K::Char('a') if self.page == Settings => self.toggle_width(),
            K::Char('0') if self.page == Settings => {
                self.st.options = model::Settings {
                    offset: self.st.options.offset,
                    ..model::Settings::default()
                };
                self.reset_view();
            }
            K::Char('l') if self.page == Help => self.show(Sources),
            _ => {}
        }
        true
    }
}
const NOTICES: &str = include_str!("../assets/NOTICE.txt");
const HELP_LINES: &[&str] = &[
    "/  Surah library, number or Arabic/English name",
    "S  Search three layers     G or Ctrl+K  Jump to 2:255",
    "J/K or Down/Up  Next/previous verse   Home/End  First/last",
    "Space or PgDn  Next screen    PgUp  Previous screen",
    "Left/Right or [ ]  Change chapter in current sequence",
    "E  English     R  Roman pronunciation     F  Focus mode",
    "B  Save/remove current verse    M  Bookmarks and JSON backups",
    "T  Today     P  All 30 days     V  Friday     X  Leave plan",
    "Enter  Advance in a portion or confirm selection",
    ",  Reading settings     +/-  Arabic size    L  Sources and licenses",
    "Esc  Return     Q  Quit    Ctrl+C  Quit from any screen",
    "D  Mark the entire active day or current Friday surah done",
    "Tab  Cycle footer controls on smaller screens",
    "A  Switch between automatic and fixed column width",
    "Pronunciation is approximate. Learn exact sounds from a reciter.",
    "ā, ī, ū: long vowels. kh: Scottish loch. th: thin. dh: this.",
    "ʾ: glottal stop. ʿ: ayn. Dots below consonants distinguish sounds.",
    "The whole-surah schedule starts at 2. Day 30 stays separate.",
    "Riyadh dates. Friday marks and the ordinary place are independent.",
    "Text mode relies on the terminal for Arabic and font sizes.",
];
struct Screen<'a> {
    out: String,
    starts: Vec<(usize, usize, usize)>,
    w: usize,
    h: usize,
    cw: usize,
    ch: usize,
    mode: Mode,
    fonts: &'a Fonts,
    bg: Color,
    ink: Color,
    accent: Color,
    muted: Color,
}
fn rgb(c: Color) -> String {
    format!("{};{};{}", c[0], c[1], c[2])
}
impl<'a> Screen<'a> {
    fn new(fonts: &'a Fonts, r: &Reader) -> Result<Self> {
        let z = term::window_size()?;
        let (w, h) = (
            usize::from(z.columns).clamp(1, 1024),
            usize::from(z.rows).clamp(1, 512),
        );
        let cw = usize::from(z.width) / w;
        let ch = usize::from(z.height) / h;
        let [bg, ink, accent, muted] = [
            [[255, 255, 255], [0, 0, 0], [0, 49, 169], [89, 89, 89]],
            [[255, 254, 250], [21, 30, 25], [33, 86, 64], [82, 95, 86]],
            [
                [14, 23, 36],
                [236, 241, 250],
                [158, 201, 255],
                [172, 188, 210],
            ],
        ][r.st.options.theme as usize];
        let mut out = format!("\x1b[0;48;2;{}m\x1b[2J", rgb(bg));
        if r.mode == Mode::Kitty {
            out.push_str("\x1b_Ga=d,d=A,q=2\x1b\\")
        }
        Ok(Self {
            starts: vec![],
            out,
            w,
            h,
            cw: if cw == 0 { 9 } else { cw.clamp(3, 80) },
            ch: if ch == 0 { 18 } else { ch.clamp(6, 140) },
            mode: r.mode,
            fonts,
            bg,
            ink,
            accent,
            muted,
        })
    }
    fn put(&mut self, y: usize, x: usize, s: &str, color: Color, selected: bool) {
        if y > self.h || x > self.w {
            return;
        }
        self.starts.push((y, 1, self.out.len()));
        let (fg, bg) = if selected {
            (self.bg, color)
        } else {
            (color, self.bg)
        };
        write!(
            self.out,
            "\x1b[{y};{x}H\x1b[38;2;{};48;2;{}m",
            rgb(fg),
            rgb(bg)
        )
        .unwrap();
        let mut remaining = self.w - x + 1;
        if s.is_ascii() && !s.bytes().any(|b| b.is_ascii_control()) {
            self.out.push_str(&s[..s.len().min(remaining)]);
            return;
        }
        for g in s.graphemes(true) {
            if g.chars().any(char::is_control) {
                continue;
            }
            let width = g.width();
            if width > remaining {
                break;
            }
            remaining -= width;
            self.out.push_str(g)
        }
    }
    // Konsole clears an extra cell around a Sixel placement using its own
    // background. Restore that margin before drawing subsequent rows.
    fn margin(&mut self, y: usize, x: usize, width: usize, rows: usize) {
        if self.mode != Mode::Sixel || std::env::var_os("KONSOLE_VERSION").is_none() {
            return;
        }
        let right = x + width / self.cw;
        self.starts.last_mut().unwrap().1 += 1;
        write!(self.out, "\x1b[48;2;{}m", rgb(self.bg)).unwrap();
        if right <= self.w {
            for yy in y..y + rows {
                write!(self.out, "\x1b[{yy};{right}H ").unwrap();
            }
        }
        if y + rows <= self.h {
            write!(
                self.out,
                "\x1b[{};{x}H{}",
                y + rows,
                " ".repeat(right.min(self.w) - x + 1)
            )
            .unwrap();
        }
    }
    fn draw(&mut self, r: &mut Reader) {
        if self.w < 38 || self.h < 12 {
            self.put(1, 1, "Resize to at least 38 x 12", self.accent, false);
            return;
        }
        let title = match r.page {
            Read => "QURAN READER",
            Library => "SURAH LIBRARY",
            Search => "SEARCH VERSES",
            Jump => "GO TO VERSE",
            Marks => "BOOKMARKS",
            Import => "IMPORT JSON",
            Export => "EXPORT JSON",
            Plan => "30-DAY READING",
            Friday => "FRIDAY READING",
            Settings => "READING SETTINGS",
            Help => "KEYBOARD & PRONUNCIATION",
            Sources => "SOURCES & LICENSES",
        };
        self.put(1, 2, &format!(" {title} "), self.accent, true);
        let info = format!("{}   /   {:?}", r.date().2, self.mode);
        if self.w > title.len() + info.len() + 8 {
            self.put(1, self.w - info.len(), &info, self.muted, false)
        }
        let height = self.h;
        self.h -= self.footer(r);
        if r.page == Read {
            self.read(r)
        } else {
            self.panel(r)
        }
        self.h = height;
        if !r.notice.is_empty() {
            self.put(
                3,
                1,
                &format!("{:width$}", r.notice, width = self.w),
                self.accent,
                true,
            )
        }
    }
    fn column_width(&self, width: i32) -> usize {
        let pixels = if width == 0 {
            (self.w * self.cw * 3 / 4).clamp(820, 1400)
        } else {
            width as usize
        };
        (pixels / self.cw).max(30).min(self.w - 3)
    }
    fn read(&mut self, r: &mut Reader) {
        let (s, a) = r.p;
        let o = r.st.options.clone();
        let completed = || {
            let days = r.st.progress.months.get(&r.date().1)?;
            let day = PORTIONS
                .iter()
                .position(|&[lo, hi]| (lo..=hi).contains(&s))?
                + 1;
            days.contains(&day).then_some(day)
        };
        let (position, total) = match r.seq {
            Some(Sequence::Daily(d)) => (daily_index(d, r.p).unwrap(), daily_total(d)),
            _ => (a, COUNTS[s - 1]),
        };
        let sub = match r.seq {
            Some(Sequence::Friday) => {
                format!("Friday {}/3", r.st.friday.len())
            }
            Some(Sequence::Daily(d)) => {
                format!("Day {d}   {position}-{total}   {}", portion(d))
            }
            None => completed().map_or_else(
                || {
                    format!(
                        "{}   {}   {}",
                        if o.english { "EN" } else { "" },
                        if o.roman { "ROM" } else { "" },
                        if o.flow && !o.english && !o.roman {
                            "Continuous"
                        } else {
                            ""
                        }
                    )
                },
                |day| format!("[x] Day {day} complete"),
            ),
        };
        let header = match r.seq {
            Some(Sequence::Daily(day)) if self.w < 65 => {
                format!("Day {day}  {position}-{total}  {s}:{a}  {}", NAMES[s - 1])
            }
            _ => format!("{s:03}  {}   {a}/{}    {sub}", NAMES[s - 1], COUNTS[s - 1]),
        };
        self.put(2, 2, &header, self.ink, false);
        let half = if o.adaptive() {
            (self.w * 46 / 100).min(1050 / self.cw)
        } else {
            o.width as usize / self.cw
        }
        .min(self.w / 2 - 2);
        if o.english && half >= 40 {
            self.columns(r, half);
            if !r.focus {
                self.put(
                    self.h,
                    2,
                    &"━".repeat(((self.w - 2) * position / total).max(1)),
                    self.accent,
                    false,
                );
            }
            return;
        }
        r.backfill = false;
        let width = self.column_width(if o.adaptive() { 0 } else { o.width });
        let left = (self.w - width) / 2 + 1;
        // Reserve the same gutter opposite the verse number. On wide
        // terminals the gutters sit outside the requested reading width.
        let cols = width.min(self.w - 12);
        let body = (self.w - cols) / 2 + 1;
        let px = cols * self.cw;
        let mut y = 4;
        let end = self.h;
        r.last_visible = r.top;
        r.next = None;
        let flow = o.flow && !o.english && !o.roman;
        if flow {
            self.flow(r, left, width, end)
        }
        if !flow {
            'verses: for n in r.top..=COUNTS[s - 1] {
                let p = (s, n);
                let from = y;
                let mut skip = if n == r.top { r.offset } else { 0 };
                let mut line_no = 0;
                let mut layers = Vec::with_capacity(4);
                if n == 1 && !opening(s).is_empty() {
                    layers.push((opening(s), 0))
                }
                layers.push((verse(p, 0), 0));
                if o.roman {
                    layers.push((verse(p, 2), 2))
                }
                if o.english {
                    layers.push((verse(p, 1), 1))
                }
                for (text, kind) in layers {
                    let rtl = kind == 0;
                    let size = if rtl { o.size } else { o.en_size } as usize;
                    let f = if self.mode == Mode::Text || (!rtl && o.system) {
                        None
                    } else {
                        Some(if rtl {
                            self.fonts.arabic(o.font as usize, text)
                        } else {
                            self.fonts.face(3, text)
                        })
                    };
                    let rows = if f.is_some() {
                        (((size as f64 * if rtl { o.spacing } else { 1.45 }) / self.ch as f64)
                            .ceil() as usize)
                            .clamp(1, end - 4)
                    } else {
                        1
                    };
                    let color = if kind == 2 { self.accent } else { self.ink };
                    for part in self.fonts.wrap(
                        text,
                        f,
                        size,
                        if f.is_some() { px - 6 } else { cols },
                        rtl,
                        o.font,
                    ) {
                        if skip > 0 {
                            skip -= 1;
                            line_no += 1;
                            continue;
                        }
                        if y + rows > end {
                            r.next = Some((p, line_no));

                            break 'verses;
                        }
                        if y == from {
                            let marked = r.st.progress.bookmarks.contains(&key(p));
                            let tag = format!("{}{:>3} ", if marked { "*" } else { " " }, n);
                            self.put(y, body - 6, &tag, self.accent, n == a);
                            r.last_visible = n;
                        }
                        if let Some(f) = f {
                            self.starts.push((y, rows, self.out.len()));
                            write!(self.out, "\x1b[{y};{}H", body).unwrap();
                            self.fonts.paint(
                                &mut self.out,
                                render::Line {
                                    mode: self.mode,
                                    center: true,
                                    text: part,
                                    rtl,
                                    size,
                                    w: px,
                                    h: rows * self.ch,
                                    bg: self.bg,
                                    fg: color,
                                    font: o.font,
                                },
                                f,
                            );
                            self.margin(y, body, px, rows);
                        } else {
                            self.put(
                                y,
                                body + cols.saturating_sub(part.width()) / 2,
                                part,
                                color,
                                false,
                            )
                        }
                        y += rows;
                        line_no += 1;
                    }
                }

                if o.english || o.roman || self.mode == Mode::Text {
                    y += 1
                }
            }
        }
        if !r.focus {
            let filled = (self.w - 2) * position / total;
            self.put(self.h, 2, &"━".repeat(filled.max(1)), self.accent, false);
        }
    }
    // Keep verse and word indices separate so paging never cuts a combining sequence.
    fn flow(&mut self, r: &mut Reader, left: usize, width: usize, end: usize) {
        let (s, a) = r.p;
        let o = &r.st.options;
        let size = o.size as usize;
        let graphic = self.mode != Mode::Text;
        let rows = if graphic {
            ((size as f64 * o.spacing / self.ch as f64).ceil() as usize).clamp(1, end - 4)
        } else {
            1
        };
        let px = width * self.cw;
        let mut line = String::new();
        let mut used = 0.;
        let mut y = 4;

        let fonts = self.fonts;
        let mut draw = |y: usize, line: &str| {
            if graphic {
                let f = self.fonts.arabic(o.font as usize, line);
                let mask = render::reading_mask(f, line, true, size, px, rows * self.ch);
                self.starts.push((y, rows, self.out.len()));
                write!(self.out, "\x1b[{y};{left}H").unwrap();
                render::image(&mut self.out, self.mode, &mask, px, self.bg, self.ink);
                self.margin(y, left, px, rows);
            } else {
                self.put(
                    y,
                    left + width.saturating_sub(line.width()) / 2,
                    line,
                    self.ink,
                    false,
                )
            }
        };
        for n in a..=COUNTS[s - 1] {
            let p = (s, n);
            let mut num = n.to_string();
            if graphic {
                num = num.chars().rev().collect()
            }
            let num: String = num
                .bytes()
                .map(|v| char::from_u32(0x660 + (v - b'0') as u32).unwrap())
                .collect();
            let marker = format!("﴿{num}﴾");
            let words = render::words(opening(s))
                .filter(|w| n == 1 && !w.is_empty())
                .chain(render::words(verse(p, 0)))
                .chain(std::iter::once(marker.as_str()));
            for (j, word) in words.enumerate().skip(if n == a { r.offset } else { 0 }) {
                let font = graphic.then(|| fonts.arabic(o.font as usize, word));
                let advance = render::advance(word, font, size, true);
                let gap = render::advance(" ", font, size, true);
                if !line.is_empty()
                    && used + advance > (if graphic { px - 6 } else { width }) as f32
                {
                    draw(y, &line);

                    y += rows;
                    if y + rows > end {
                        r.next = Some((p, j));
                        return;
                    }

                    line.clear();
                    used = 0.;
                }
                if !line.is_empty() {
                    line.push(' ')
                }
                line.push_str(word);
                used += advance + gap;
            }
        }
        if !line.is_empty() {
            draw(y, &line);
        }
    }
    fn panel(&mut self, r: &mut Reader) {
        let o = &r.st.options;
        let hint = match r.page {
            Library => "Find by number or Arabic or English name",
            Search => "Search Arabic, English or pronunciation",
            Marks => "Saved verses and progress backups",
            Import => "Path to a local JSON backup. Existing progress will be merged.",
            Export => "Path for a new JSON backup",
            Jump => "Verse or surah:ayah, for example 2:255",
            Plan => "Choose a day and starting surah",
            Friday => "Complete all three to return to your regular place",
            Settings => "Reading preferences are saved automatically",
            _ => "",
        };
        self.put(3, 2, hint, self.muted, false);
        let input = matches!(r.page, Search | Jump | Library | Import | Export);
        if input {
            let ar_query = matches!(r.page, Search | Library)
                && self.mode != Mode::Text
                && r.q.chars().any(|c| ('\u{0600}'..='\u{06ff}').contains(&c))
                && r.q
                    .chars()
                    .all(|c| c == ' ' || ('\u{0600}'..='\u{06ff}').contains(&c));
            if ar_query {
                let w = (self.w - 6).min(90) * self.cw;
                let f = self.fonts.arabic(0, &r.q);
                let mask = render::mask(f, &r.q, true, self.ch, w, 2 * self.ch);
                self.starts.push((5, 2, self.out.len()));
                write!(self.out, "\x1b[5;3H").unwrap();
                render::image(&mut self.out, self.mode, &mask, w, self.bg, self.accent);
                self.margin(5, 3, w, 2);
            } else {
                self.put(5, 2, &format!("> {}_", r.q), self.accent, false)
            }
        }
        let start = if input { 7 } else { 5 };
        let limit = (self.h - start - 1).min(if r.page == Search { 15 } else { usize::MAX });
        r.visible = limit;
        r.first = (r.sel / limit) * limit;
        let count = r.count();
        let (today, month, _) = r.date();
        for i in r.first..(r.first + limit).min(count) {
            let selected = i == r.sel;
            let mut preview_ar = None;
            let mut highlight = None;
            let text = match r.page {
                Library => {
                    let s = r.hits[i].0 as usize;
                    if self.mode != Mode::Text {
                        preview_ar = Some(arabic(s))
                    }
                    format!(
                        "{s:03}   {:18}  {:3} verses  {}",
                        NAMES[s - 1],
                        COUNTS[s - 1],
                        if preview_ar.is_some() { "" } else { arabic(s) }
                    )
                }
                Marks | Search => {
                    let (s, a, k) = r.hits[i];
                    let (p, k) = ((s as usize, a as usize), k as usize);
                    let t = verse(p, k);
                    let mut preview = t;
                    if r.page == Search {
                        let q = r.query.as_str();
                        if let Some(pos) = fold(t).find(q) {
                            let mut offset = 0;
                            let mut first = None;
                            for token in t.split_whitespace() {
                                let index = token.as_ptr() as usize - t.as_ptr() as usize;
                                let len = fold(token).len();
                                if len == 0 {
                                    continue;
                                }
                                offset += len;
                                if offset > pos {
                                    first.get_or_insert(index);
                                }
                                if offset >= pos + q.len() {
                                    let begin = first.unwrap_or(index);
                                    preview = &t[begin..];
                                    highlight = Some(&t[begin..index + token.len()]);
                                    break;
                                }
                                offset += 1;
                            }
                        }
                    }
                    if k == 0 && self.mode != Mode::Text {
                        preview_ar = Some(preview);
                        preview = ""
                    }
                    format!("{:7} {:16} {}", key(p), NAMES[p.0 - 1], preview)
                }
                Friday => {
                    let s = FRIDAY[i];
                    format!(
                        "[{}]   {s}   {}",
                        if r.st.friday.contains(&s) { "x" } else { " " },
                        NAMES[s - 1]
                    )
                }
                Plan => {
                    let done =
                        r.st.progress
                            .months
                            .get(&month)
                            .is_some_and(|v| v.contains(&(i + 1)));
                    format!(
                        "[{}] Day {:2}  {}  {} {} {}",
                        if done { "x" } else { " " },
                        i + 1,
                        r.st.plan_count(&month, i + 1),
                        portion(i + 1),
                        if today == i + 1 { "Today" } else { "" },
                        if selected {
                            format!(" > {}", NAMES[daily_surahs(i + 1).nth(r.sub).unwrap() - 1])
                        } else {
                            String::new()
                        }
                    )
                }
                Settings => {
                    let (name, val) = match i {
                        0 => (
                            "Theme",
                            ["Modus Operandi", "Calm light", "Night"][o.theme as usize].to_owned(),
                        ),
                        1 => ("Arabic font", render::FONTS[o.font as usize].into()),
                        2 => ("Arabic size", o.size.to_string()),
                        3 => ("Line spacing", format!("{:.2}", o.spacing)),
                        4 => (
                            "Column width",
                            if o.adaptive() {
                                "Auto".into()
                            } else {
                                format!("{} px", o.width)
                            },
                        ),
                        5 => (
                            "English font",
                            if o.system {
                                "Terminal"
                            } else {
                                "JetBrains Mono"
                            }
                            .into(),
                        ),
                        6 => ("English size", o.en_size.to_string()),
                        7 => (
                            "Arabic layout",
                            if o.flow {
                                "Continuous"
                            } else {
                                "Verse by verse"
                            }
                            .into(),
                        ),
                        8 => ("Hijri adjustment", format!("{:+}", o.offset)),
                        _ => ("Renderer", format!("{:?}", r.mode)),
                    };
                    format!("{name:22}  {val}")
                }
                Help => HELP_LINES[i].to_owned(),
                Sources => NOTICES.lines().nth(i).unwrap_or_default().to_string(),
                _ => String::new(),
            };
            self.put(
                start + i - r.first,
                2,
                &format!(" {text} "),
                if selected { self.accent } else { self.ink },
                selected,
            );
            if preview_ar.is_none() {
                if let Some(hit) = highlight {
                    self.put(start + i - r.first, 28, hit, self.accent, !selected)
                }
            }
            if let Some(ar) = preview_ar {
                let x = if r.page == Library { 39 } else { 29 };
                if self.w > x + 4 {
                    let w = (self.w - x).min(98) * self.cw;
                    let face = self.fonts.arabic(0, ar);
                    let size = (self.ch * 2 / 3).max(8);
                    let preview = render::lines(ar, Some(face), size, w - 6, true)[0];
                    let mut mask = render::mask(face, preview, true, size, w, self.ch);
                    self.starts.push((start + i - r.first, 1, self.out.len()));
                    write!(self.out, "\x1b[{};{x}H", start + i - r.first).unwrap();
                    let (bg, fg) = if selected {
                        (self.accent, self.bg)
                    } else {
                        (self.bg, self.ink)
                    };
                    if let Some(hit) = highlight {
                        let highlight_w =
                            (render::advance(hit, Some(face), size, true).ceil() as usize + 3)
                                .min(w);
                        for row in mask.chunks_exact_mut(w) {
                            for v in &mut row[w - highlight_w..] {
                                *v = 255 - *v
                            }
                        }
                    }
                    render::image(&mut self.out, self.mode, &mask, w, bg, fg);
                    self.margin(start + i - r.first, x, w, 1);
                }
            }
        }
        self.put(
            self.h - 1,
            2,
            &if count > 0 {
                format!("{} / {count}", r.sel + 1)
            } else if matches!(r.page, Search | Library | Marks) {
                "No results".into()
            } else {
                String::new()
            },
            self.accent,
            false,
        )
    }
}
struct Guard;
impl Drop for Guard {
    fn drop(&mut self) {
        let _ = execute!(
            io::stdout(),
            event::DisableBracketedPaste,
            term::EnableLineWrap,
            cursor::Show,
            crossterm::style::ResetColor,
            term::LeaveAlternateScreen
        );
        let _ = term::disable_raw_mode();
    }
}
pub fn run(st: State, mode: Mode, action: &str) -> Result<()> {
    let mut r = Reader::new(st, mode);
    if action.is_empty() && r.st.plan_month == r.date().1 {
        if let Some(day) = r.st.active_day.filter(|&day| {
            daily_index(day, r.p).is_some() && r.st.plan_positions.get(&day) == Some(&r.p)
        }) {
            r.seq = Some(Sequence::Daily(day));
            r.month.clone_from(&r.st.plan_month);
        }
    } else if action != "--friday" {
        r.st.active_day = None;
    }
    if action == "--today" {
        let d = r.date().0;
        r.daily(d, 1)
    }
    if action == "--friday" {
        r.friday(18)
    }
    let fonts = Fonts::new();
    term::enable_raw_mode()?;
    let _guard = Guard;
    // Register SIGWINCH before sampling the first window size. A terminal can
    // finish maximizing while we are still encoding or writing the first frame.
    event::poll(Duration::ZERO)?;
    execute!(
        io::stdout(),
        term::EnterAlternateScreen,
        cursor::Hide,
        term::DisableLineWrap,
        event::EnableBracketedPaste
    )?;
    let mut last = if dir().join("state.json").exists() {
        std::fs::read(dir().join("state.json"))?
    } else {
        vec![]
    };
    let mut frame = frame::Frame::default();
    let mut buffer = io::BufWriter::new(io::stdout().lock());
    let mut redraw = true;
    loop {
        if redraw {
            let mut screen = Screen::new(&fonts, &r)?;
            screen.draw(&mut r);
            frame.present(&screen, &mut buffer)?;
            let bytes = serde_json::to_vec(&r.st)?;
            if bytes != last {
                atomic(&dir().join("state.json"), &bytes)?;
                last = bytes
            }
            redraw = false;
        }
        let midnight = 86400
            - (std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs()
                + 10800)
                % 86400;
        if !event::poll(Duration::from_secs(midnight))? {
            let old = r.st.date.clone();
            r.st.refresh();
            redraw = old != r.st.date;
            continue;
        }
        r.st.refresh();
        match event::read()? {
            Event::Key(k) if k.kind != event::KeyEventKind::Release => {
                if !r.input(k.code, k.modifiers.contains(Mod::CONTROL)) {
                    break;
                }
            }
            Event::Paste(s) if matches!(r.page, Jump | Search | Library | Import | Export) => {
                for c in s.chars().filter(|c| !c.is_control()) {
                    if r.q.len() + c.len_utf8() > 4096 {
                        break;
                    }
                    r.q.push(c);
                }
                r.filter()
            }
            Event::Resize(..) => {
                frame = frame::Frame::default();
                r.bar_page = 0;
                r.reset_view()
            }
            _ => continue,
        }
        redraw = true;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn reader() -> Reader {
        Reader::new(
            State {
                place: (2, 255),
                ..Default::default()
            },
            Mode::Text,
        )
    }
    #[test]
    fn every_day_opens_with_fatihah_and_finishes_on_its_last_verse() {
        let mut r = reader();
        let month = r.date().1;
        for (i, &[first, last]) in PORTIONS.iter().enumerate() {
            let day = i + 1;
            r.show(Plan);
            r.sel = i;
            r.input(K::Enter, false);
            assert_eq!(r.p, (1, 1));
            let total = 7 + COUNTS[first - 1..last].iter().sum::<usize>();
            assert_eq!(r.st.plan_count(&month, day), format!("1-{total}"));
            r.input(K::End, false);
            r.input(K::Down, false);
            assert_eq!(r.p, (first, 1));
            assert_eq!(r.st.plan_count(&month, day), format!("8-{total}"));
            r.input(K::Up, false);
            assert_eq!(r.p, (1, 7));
            r.input(K::Enter, false);
            assert_eq!(r.p, (first, 1));
            r.go((last, COUNTS[last - 1] - 1));
            assert!(r.seq.is_some());
            assert!(!r
                .st
                .progress
                .months
                .get(&month)
                .is_some_and(|days| days.contains(&day)));
            r.input(K::Char('j'), false);
            assert!(r.seq.is_none());
            assert!(r.st.progress.months[&month].contains(&day));
            assert!(r.notice.contains(&format!("{total}-{total}")));
        }
    }
    #[test]
    fn resume_and_page_to_the_end_of_a_portion() {
        let mut r = reader();
        r.daily(22, 46);
        r.go((46, 12));
        r.stop();
        r.daily(1, 1);
        let state = serde_json::from_slice(&serde_json::to_vec(&r.st).unwrap()).unwrap();
        let mut r = Reader::new(state, Mode::Text);
        r.show(Plan);
        r.sel = 21;
        r.input(K::Char('r'), false);
        assert_eq!(r.p, (46, 12));
        r.go((49, 15));
        r.next = None;
        r.input(K::PageDown, false);
        assert_eq!(r.p, (49, 18));
        assert!(r.st.progress.months[&r.date().1].contains(&22));
    }
    #[test]
    fn friday_preserves_plan_and_place() {
        let mut r = reader();
        r.daily(1, 2);
        r.go((2, 255));
        r.friday(36);
        assert_eq!(r.st.place, (2, 255));
        r.advance();
        assert_eq!(r.p, (67, 1));
        r.advance();
        assert_eq!(r.p, (18, 1));
        r.advance();
        assert_eq!(r.p, (2, 255));
        assert!(matches!(r.seq, Some(Sequence::Daily(1))));
        r.advance();
        assert!(r.st.progress.months[&r.date().1].contains(&1));
        r.daily(30, 113);
        r.advance();
        assert_eq!(r.p, (114, 1));
        r.advance();
        assert!(r.st.progress.months[&r.date().1].contains(&30));
    }
    #[test]
    fn completion_feedback_tracks_actual_month_progress() {
        let mut r = reader();
        r.daily(22, 46);
        r.input(K::Char('d'), false);
        assert!(r.notice.starts_with("Day 22 complete   1/30 days"));
        r.daily(22, 49);
        r.input(K::Enter, false);
        assert!(r.notice.starts_with("Day 22 complete   1/30 days"));
        r.show(Plan);
        r.sel = 21;
        r.input(K::Char(' '), false);
        assert!(r.notice.contains("reopened   0/30"));
    }
    #[test]
    fn month_rollover_does_not_mark_another_month() {
        let mut r = reader();
        r.daily(1, 2);
        r.month = "1400-01".into();
        r.complete();
        assert!(r.st.progress.months.is_empty());
    }
    #[test]
    fn menu_and_inputs() {
        let mut r = reader();
        r.show(Library);
        r.q = "الفاتحة".into();
        r.filter();
        r.accept();
        assert_eq!(r.p, (1, 1));
        r.show(Jump);
        r.q = "۲:٢٥٥".into();
        r.accept();
        assert_eq!(r.p, (2, 255));
        r.input(K::Char('b'), false);
        r.show(Marks);
        assert_eq!(r.hits.len(), 1);
        r.input(K::Delete, false);
        assert!(r.hits.is_empty());
        r.show(Search);
        r.q = "mercy".into();
        r.filter();
        assert!(r.hits.len() > 15);
        r.accept();
        assert_eq!(r.page, Read);
        r.show(Plan);
        r.input(K::End, false);
        r.input(K::Right, false); // Al-Fatihah to Al-Bayyinah
        r.input(K::Right, false);
        r.accept();
        assert_eq!(r.p, (99, 1))
    }
    #[test]
    fn long_verse_paging() {
        let fonts = Fonts::new();
        for mode in [Mode::Text, Mode::Kitty, Mode::Sixel] {
            let mut r = reader();
            r.mode = mode;
            for flow in [true, false] {
                r.go((2, 282));
                r.st.options.flow = flow;
                r.st.options.english = false;
                let mut screen = Screen {
                    out: String::new(),
                    starts: vec![],
                    w: 60,
                    h: 19,
                    cw: 8,
                    ch: 16,
                    mode,
                    fonts: &fonts,
                    bg: [255; 3],
                    ink: [0; 3],
                    accent: [20; 3],
                    muted: [40; 3],
                };
                screen.draw(&mut r);
                assert!(!screen.out.is_empty());
                let next = r.next.unwrap();
                assert_ne!(next, ((2, 282), 0));
                r.scroll(true);
                assert_eq!((r.p, r.offset), next);
                r.scroll(false);
                assert_eq!((r.p, r.offset), ((2, 282), 0));
            }
        }
    }
}
