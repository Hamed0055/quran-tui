// A row includes all its cursor-positioned writes. Graphics can occupy
// multiple rows, so update overlapping old and new bands as a unit.
use super::*;

#[derive(Default)]
pub(super) struct Frame {
    rows: Vec<String>,
    bands: Vec<std::ops::Range<usize>>,
    geometry: Option<(usize, usize, usize, usize, Mode, Color)>,
}
impl Frame {
    pub fn present(&mut self, screen: &Screen, out: &mut impl io::Write) -> io::Result<()> {
        let geometry = Some((
            screen.w,
            screen.h,
            screen.cw,
            screen.ch,
            screen.mode,
            screen.bg,
        ));
        let mut rows = vec![String::new(); screen.h + 1];
        let mut bands = Vec::new();
        for (idx, &(y, height, start)) in screen.starts.iter().enumerate() {
            let end = screen
                .starts
                .get(idx + 1)
                .map_or(screen.out.len(), |entry| entry.2);
            rows[y].push_str(&screen.out[start..end]);
            if height > 1 {
                bands.push(y..(y + height).min(rows.len()));
            }
        }
        if self.geometry != geometry {
            out.write_all(screen.out.as_bytes())?;
        } else {
            let mut dirty: Vec<_> = rows.iter().zip(&self.rows).map(|(a, b)| a != b).collect();
            loop {
                let mut changed = false;
                for span in self.bands.iter().chain(&bands) {
                    let slice = &mut dirty[span.clone()];
                    if slice.contains(&true) && slice.contains(&false) {
                        slice.fill(true);
                        changed = true;
                    }
                }
                if !changed {
                    break;
                }
            }
            for (y, &changed) in dirty.iter().enumerate() {
                if changed {
                    if screen.mode == Mode::Kitty {
                        write!(out, "\x1b_Ga=d,d=Y,y={y},q=2\x1b\\")?;
                    }
                    write!(out, "\x1b[{y};1H\x1b[0;48;2;{}m\x1b[2K", rgb(screen.bg))?;
                }
            }
            // Preserve drawing order: row backgrounds precede both columns.
            for (i, &(y, _, start)) in screen.starts.iter().enumerate() {
                if dirty[y] {
                    let end = screen.starts.get(i + 1).map_or(screen.out.len(), |e| e.2);
                    out.write_all(&screen.out.as_bytes()[start..end])?;
                }
            }
        }
        self.geometry = geometry;
        self.rows = rows;
        self.bands = bands;
        out.flush()
    }
}
