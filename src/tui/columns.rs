// Pair verses by reference. Wrap each language independently, then use the
// taller cell for the row so that the next two verses always start together.
use super::*;

struct Cell<'a> {
    lines: Vec<(&'static str, Color)>,
    face: Option<&'a rustybuzz::Face<'static>>,
    size: usize,
    rows: usize,
    rtl: bool,
}

impl Cell<'_> {
    fn page(&self, page: usize, height: usize) -> (&[(&'static str, Color)], bool) {
        let count = height / self.rows;
        let start = (page * count).min(self.lines.len());
        let end = (start + count).min(self.lines.len());
        (&self.lines[start..end], end < self.lines.len())
    }
}

impl<'a> Screen<'a> {
    fn cell(&self, p: Place, o: &crate::model::Settings, cols: usize, rtl: bool) -> Cell<'a> {
        let text = verse(p, usize::from(!rtl));
        let size = if rtl { o.size } else { o.en_size } as usize;
        let face = if self.mode == Mode::Text || (!rtl && o.system) {
            None
        } else if rtl {
            Some(self.fonts.arabic(o.font as usize, text))
        } else {
            Some(self.fonts.face(3, if o.roman { verse(p, 2) } else { text }))
        };
        let rows = if face.is_some() {
            let spacing = if rtl { o.spacing } else { 1.45 };
            ((size as f64 * spacing / self.ch as f64).ceil() as usize).clamp(1, self.h - 4)
        } else {
            1
        };
        let width = if face.is_some() {
            cols * self.cw - 6
        } else {
            cols
        };
        let mut lines = Vec::new();
        let mut add = |s, color| {
            lines.extend(
                self.fonts
                    .wrap(s, face, size, width, rtl, o.font)
                    .into_iter()
                    .map(|line| (line, color)),
            );
        };
        if rtl && p.1 == 1 && !opening(p.0).is_empty() {
            add(opening(p.0), self.ink);
        }
        add(text, self.ink);
        if !rtl && o.roman {
            add(verse(p, 2), self.accent);
        }
        Cell {
            lines,
            face,
            size,
            rows,
            rtl,
        }
    }

    pub(super) fn columns(&mut self, r: &mut Reader, half: usize) {
        let (s, selected) = r.p;
        let o = &r.st.options;
        let mid = self.w.div_ceil(2);
        let cols = half - 6;
        let height = self.h - 4;
        // After a jump there is no page history. Fit whole preceding rows
        // above the selection so repeated Up moves stay on the same page.
        if std::mem::take(&mut r.backfill) {
            let mut remaining = height;
            for n in (1..=selected).rev() {
                let ar = self.cell((s, n), o, cols, true);
                let en = self.cell((s, n), o, cols, false);
                let tall = (ar.lines.len() * ar.rows).max(en.lines.len() * en.rows);
                if tall > remaining {
                    break;
                }
                r.top = n;
                remaining = remaining.saturating_sub(tall + 1);
            }
        }
        let first = r.top;
        r.last_visible = first;
        let mut y = 4;
        let base = self.bg;
        let blend = |amount: u16| {
            std::array::from_fn(|i| {
                ((u16::from(base[i]) * (100 - amount) + u16::from(self.accent[i]) * amount) / 100)
                    as u8
            })
        };
        let shade = blend(13);
        let rule = blend(29);
        r.next = None;
        for n in first..=COUNTS[s - 1] {
            let p = (s, n);
            let page = if n == first { r.offset } else { 0 };
            if y >= self.h {
                r.next = Some((p, 0));
                break;
            }
            let ar = self.cell(p, o, cols, true);
            let en = self.cell(p, o, cols, false);
            let (right, more_right) = ar.page(page, height);
            let (left, more_left) = en.page(page, height);
            let tall = (right.len() * ar.rows).max(left.len() * en.rows);
            if y + tall > self.h {
                r.next = Some((p, 0));
                break;
            }
            r.last_visible = n;
            self.bg = if n == selected { shade } else { base };
            for row in y..y + tall {
                if n == selected {
                    self.put(row, mid - half, &" ".repeat(half * 2 + 1), self.ink, false);
                }
                self.put(row, mid, "│", rule, false);
            }
            let marked = r.st.progress.bookmarks.contains(&key(p));
            let number = n.to_string();
            let arabic_number: String = number
                .bytes()
                .map(|d| char::from_u32(0x660 + u32::from(d - b'0')).unwrap())
                .collect();
            let label_row = y + (tall.min(ar.rows) - 1) / 2;
            self.put(
                label_row,
                mid + half - 4,
                &format!("{}{:>3}", if marked { "*" } else { " " }, arabic_number),
                self.accent,
                false,
            );
            self.put(label_row, mid - half + 1, &number, self.accent, false);
            for (cell, lines, x) in [(&en, left, mid - half + 5), (&ar, right, mid + 1)] {
                // Center a short single translation to the pixel, even when
                // the two scripts differ by an odd number of terminal rows.
                let rows = if lines.len() == 1 && cell.face.is_some() {
                    tall.min(cell.rows + 1)
                } else {
                    cell.rows
                };
                let top = y + (tall - lines.len() * rows) / 2;
                for (i, &(text, fg)) in lines.iter().enumerate() {
                    let row = top + i * rows;
                    if let Some(face) = cell.face {
                        self.starts.push((row, rows, self.out.len()));
                        write!(self.out, "\x1b[{row};{x}H").unwrap();
                        self.fonts.paint(
                            &mut self.out,
                            render::Line {
                                mode: self.mode,
                                text,
                                rtl: cell.rtl,
                                size: cell.size,
                                w: cols * self.cw,
                                h: rows * self.ch,
                                bg: self.bg,
                                fg,
                                font: o.font,
                                center: false,
                            },
                            face,
                        );
                        self.margin(row, x, cols * self.cw, rows);
                    } else {
                        let pad = if cell.rtl {
                            cols.saturating_sub(text.width())
                        } else {
                            0
                        };
                        self.put(row, x + pad, text, fg, false);
                    }
                }
            }
            self.bg = base;
            if more_left || more_right {
                r.next = Some((p, page + 1));
                break;
            }
            y += tall;
            if y < self.h && n < COUNTS[s - 1] {
                let bar = "─".repeat(half);
                self.put(y, mid - half, &format!("{bar}┼{bar}"), rule, false);
                y += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn text_screen(fonts: &Fonts) -> Screen<'_> {
        Screen {
            out: String::new(),
            starts: vec![],
            w: 180,
            h: 42,
            cw: 9,
            ch: 18,
            mode: Mode::Text,
            fonts,
            bg: [255; 3],
            ink: [0; 3],
            accent: [20; 3],
            muted: [40; 3],
        }
    }

    #[test]
    fn highlight_moves_without_scrolling_and_returns_across_pages() {
        let fonts = Fonts::new();
        let mut r = Reader::new(State::default(), Mode::Text);
        r.st.options.english = true;
        r.daily(22, 46);
        r.go((46, 12));
        let render = |r: &mut Reader| {
            let mut screen = text_screen(&fonts);
            screen.draw(r);
            screen.out
        };
        let selected_row = |out: &str| {
            let (before, _) = out.split_once("48;2;224;224;224m").unwrap();
            before
                .rsplit_once('H')
                .unwrap()
                .0
                .rsplit_once('[')
                .unwrap()
                .1
                .split_once(';')
                .unwrap()
                .0
                .parse::<usize>()
                .unwrap()
        };
        assert_eq!(selected_row(&render(&mut r)), 4);
        let last = r.last_visible;
        assert!(last > 12 && last < 35);
        r.input(K::Down, false);
        assert!(selected_row(&render(&mut r)) > 4);
        assert_eq!((r.top, r.st.place), (12, (46, 13)));
        for _ in 13..=last {
            r.input(K::Char('j'), false);
            render(&mut r);
        }
        assert_eq!(r.top, last + 1);
        r.input(K::Up, false);
        assert!(selected_row(&render(&mut r)) > 4);
        assert_eq!((r.top, r.p.1), (12, last));
        r.input(K::Char('d'), false);
        assert!(render(&mut r).contains("1/30 days"));
        r.input(K::Char('k'), false);
        assert!(render(&mut r).contains("[x] Day 22 complete"));
        r.go((46, 12));
        r.input(K::Up, false);
        assert!(selected_row(&render(&mut r)) > 4);
        assert_eq!(r.p, (46, 11));
    }

    #[test]
    fn parallel_reading_keeps_verses_paired() {
        let fonts = Fonts::new();
        let mut r = Reader::new(State::default(), Mode::Text);
        let mut screen = text_screen(&fonts);
        r.go((1, 1));
        screen.draw(&mut r);
        // Inspect actual cursor positions, including RTL padding in text mode.
        let column = |text: &str| {
            let start = screen.out.find(text).unwrap();
            let command = screen.out[..start].rsplit_once('H').unwrap().0;
            command
                .rsplit_once(';')
                .unwrap()
                .1
                .parse::<usize>()
                .unwrap()
        };
        let center = column("│");
        assert!(column(verse((1, 1), 1)) + verse((1, 1), 1).width() <= center);
        assert!(column(verse((1, 1), 0)) > center);
        assert!(r.next.is_none());
        r.go((2, 282));
        screen.h = 14;
        screen.w = 92;
        let mut pages = 0;
        let mut collected = [Vec::new(), Vec::new()];
        loop {
            for (k, layer) in collected.iter_mut().enumerate() {
                let cell = screen.cell(r.p, &r.st.options, 36, k == 0);
                let (lines, _) = cell.page(r.offset, 10);
                layer.extend(lines.iter().map(|l| l.0));
            }
            screen.columns(&mut r, 42);
            pages += 1;
            if r.next.is_none_or(|(p, _)| p != r.p) {
                break;
            }
            assert!(pages < 20);
            r.scroll(true);
        }
        assert!(pages > 1);
        for (k, layer) in collected.iter().enumerate() {
            assert_eq!(layer.join(" "), verse((2, 282), k));
        }
        r.scroll(false);
        assert_eq!(r.offset, pages - 2);
        r.input(K::Char('e'), false);
        assert_eq!(r.offset, 0);
        assert!(r.history.is_empty());
    }
}
