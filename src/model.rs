pub use crate::fold::{digits, fold};
use crate::reference::*;
use anyhow::{ensure, Result};
use icu_calendar::{cal::Hijri, Date};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

pub const FRIDAY: [usize; 3] = [18, 36, 67];
pub type Place = (usize, usize);
pub fn valid((s, a): Place) -> bool {
    (1..=114).contains(&s) && (1..=COUNTS[s - 1]).contains(&a)
}
pub fn jump(s: &str, current: usize) -> Option<Place> {
    let t = digits(s);
    if !t
        .split(':')
        .all(|v| (1..=3).contains(&v.trim().len()) && v.trim().bytes().all(|c| c.is_ascii_digit()))
    {
        return None;
    }
    let (n, v) = match t.split_once(':') {
        Some((n, v)) => (n.trim().parse().ok()?, v),
        None => (current, t.as_str()),
    };
    let p = (n, v.trim().parse().ok()?);
    valid(p).then_some(p)
}

// The first 114 offsets map chapters to rows. Following offsets index UTF-8 slices.
const INDEX: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/offsets"));
const TEXT: &str = include_str!(concat!(env!("OUT_DIR"), "/text"));
const WORDS: &str = include_str!(concat!(env!("OUT_DIR"), "/words"));
const TOKENS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/tokens"));
pub fn verify() -> bool {
    Sha256::new()
        .chain_update(INDEX)
        .chain_update(TEXT)
        .chain_update(WORDS)
        .chain_update(TOKENS)
        .finalize()[..]
        == include_bytes!(concat!(env!("OUT_DIR"), "/digest"))[..]
}
fn offset(i: usize) -> usize {
    let j = i * 3;
    u32::from_le_bytes([INDEX[j], INDEX[j + 1], INDEX[j + 2], 0]) as usize
}
fn field(i: usize) -> &'static str {
    &TEXT[offset(114 + i)..offset(115 + i)]
}
pub fn arabic(s: usize) -> &'static str {
    field(2 * (s - 1))
}
pub fn opening(s: usize) -> &'static str {
    field(2 * s - 1)
}
pub fn verse((s, a): Place, k: usize) -> &'static str {
    field(228 + (offset(s - 1) + a - 1) * 3 + k)
}
// The caller folds once and can reuse the query for highlighting.
pub fn search(q: &str) -> impl Iterator<Item = (Place, usize)> + '_ {
    // One bit per candidate field. Stream verses in order and verify phrase
    // boundaries against the original layer only when its first word matched.
    let mut candidates = [0u8; 6236];
    let first = q.split_once(' ').map(|(w, _)| w);
    let mut tokens = TOKENS;
    let mut remaining = WORDS;
    for (pos, _) in WORDS.match_indices(first.unwrap_or(q)) {
        if pos < WORDS.len() - remaining.len() {
            continue;
        }
        let before = &WORDS[WORDS.len() - remaining.len()..pos];
        let skip = before.as_bytes().iter().filter(|&&b| b == b'\n').count();
        for _ in 0..skip {
            let len = u16::from_le_bytes([tokens[0], tokens[1]]) as usize;
            tokens = &tokens[2 + len..];
        }
        let (tail, rest) = WORDS[pos..].split_once('\n').unwrap();
        remaining = rest;
        let len = u16::from_le_bytes([tokens[0], tokens[1]]) as usize;
        let (list, rest) = tokens[2..].split_at(len);
        tokens = rest;
        if first.is_some_and(|w| !tail.ends_with(w)) {
            continue;
        }
        let (mut field, mut shift) = (0usize, 0);
        for &byte in list {
            field += usize::from(byte & 127) << shift;
            if byte < 128 {
                candidates[field / 3] |= 1 << (field % 3);
                shift = 0;
            } else {
                shift += 7;
            }
        }
    }
    COUNTS
        .iter()
        .enumerate()
        .flat_map(|(i, &count)| (1..=count).map(move |a| (i + 1, a)))
        .zip(candidates)
        .filter_map(move |(p, bits)| {
            if bits == 0 {
                return None;
            }
            (0..3)
                .find(|k| {
                    bits & (1 << k) != 0 && (first.is_none() || fold(verse(p, *k)).contains(q))
                })
                .map(|k| (p, k))
        })
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: u32,
    pub font: u32,
    pub system: bool,
    pub size: i32,
    pub spacing: f64,
    pub width: i32,
    pub auto_width: Option<bool>,
    pub en_size: i32,
    pub flow: bool,
    pub offset: i32,
    pub english: bool,
    pub roman: bool,
    pub collapsed: bool,
}
#[cfg(feature = "tui")]
impl Settings {
    pub fn adaptive(&self) -> bool {
        // Adopt auto sizing for the old default, preserving custom widths.
        self.auto_width.unwrap_or(self.width == 820)
    }
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: 0,
            font: 0,
            system: false,
            size: 22,
            spacing: 1.7,
            width: 820,
            auto_width: None,
            en_size: 13,
            flow: false,
            offset: 0,
            english: true,
            roman: false,
            collapsed: false,
        }
    }
}
#[derive(Default, Serialize, Deserialize, Clone)]
pub struct Backup {
    pub format: String,
    pub bookmarks: BTreeSet<String>,
    pub months: BTreeMap<String, BTreeSet<usize>>,
}
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct State {
    pub options: Settings,
    pub place: Place,
    pub progress: Backup,
    pub date: String,
    pub friday: BTreeSet<usize>,
    pub plan_month: String,
    pub plan_positions: BTreeMap<usize, Place>,
    pub active_day: Option<usize>,
}
pub fn dir() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .filter(|p| Path::new(p).is_absolute())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").expect("Set HOME or XDG_DATA_HOME"))
                .join(".local/share")
        })
        .join("org.offline.QuranReader.Tui")
}
pub fn atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}
impl State {
    pub fn load() -> Result<Self> {
        let path = dir().join("state.json");
        let mut s: Self = if path.try_exists()? {
            serde_json::from_slice(&fs::read(path)?)?
        } else {
            Self::default()
        };
        if !valid(s.place) {
            s.place = (1, 1)
        }
        s.options.theme = s.options.theme.min(2);
        s.options.font = s.options.font.min(7);
        s.options.size = s.options.size.clamp(19, 46);
        s.options.en_size = s.options.en_size.clamp(12, 22);
        s.options.spacing = s.options.spacing.clamp(1.5, 2.8);
        s.options.width = s.options.width.clamp(560, 1400);
        s.options.offset = s.options.offset.clamp(-2, 2);
        s.friday.retain(|v| FRIDAY.contains(v));
        s.progress.format = "quran-reader-progress-v1".into();
        s.progress.bookmarks.retain(|k| parse_key(k).is_some());
        s.refresh();
        Ok(s)
    }
    pub fn plan_count(&self, month: &str, day: usize) -> String {
        let total = daily_total(day);
        let current = if self
            .progress
            .months
            .get(month)
            .is_some_and(|set| set.contains(&day))
        {
            total
        } else if self.plan_month == month {
            self.plan_positions
                .get(&day)
                .and_then(|&p| daily_index(day, p))
                .unwrap_or(0)
        } else {
            0
        };
        format!("{current}-{total}")
    }
    pub fn save(&self) -> Result<()> {
        fs::create_dir_all(dir())?;
        atomic(&dir().join("state.json"), &serde_json::to_vec(self)?)
    }
    pub fn refresh(&mut self) {
        let date = riyadh().to_string();
        if self.date != date {
            self.date = date;
            self.friday.clear()
        }
    }
    pub fn merge(&mut self, data: &[u8]) -> Result<(usize, usize)> {
        ensure!(data.len() <= 2_000_000, "File exceeds 2 MB");
        let b: Backup = serde_json::from_slice(data)?;
        ensure!(
            b.format == "quran-reader-progress-v1"
                && b.bookmarks.iter().all(|k| parse_key(k).is_some()),
            "Invalid backup or verse"
        );
        for (k, days) in &b.months {
            ensure!(
                k.split_once('-')
                    .is_some_and(|(y, m)| (3..=4).contains(&y.len())
                        && y.bytes().all(|c| c.is_ascii_digit())
                        && m.len() == 2
                        && m.bytes().all(|c| c.is_ascii_digit())
                        && m.parse::<usize>().is_ok_and(|n| (1..=12).contains(&n)))
                    && days.iter().all(|d| (1..=30).contains(d)),
                "Invalid month or day"
            );
        }
        let old = self.progress.bookmarks.len();
        self.progress.bookmarks.extend(b.bookmarks);
        let mut added = 0;
        for (k, days) in b.months {
            let set = self.progress.months.entry(k).or_default();
            let n = set.len();
            set.extend(days);
            added += set.len() - n
        }
        Ok((self.progress.bookmarks.len() - old, added))
    }
}
pub fn parse_key(k: &str) -> Option<Place> {
    let p = jump(k, 0)?;
    (key(p) == k).then_some(p)
}
pub fn key((s, a): Place) -> String {
    format!("{s}:{a}")
}
fn riyadh() -> i64 {
    (std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
        + 10800)
        / 86400
}
pub fn hijri(offset: i32) -> (usize, String, String) {
    let h = Date::from_rata_die(
        icu_calendar::types::RataDie::new(719163 + riyadh() + i64::from(offset)),
        Hijri::new_umm_al_qura(),
    );
    let y = h.year().extended_year();
    let m = h.month().ordinal;
    let day = h.day_of_month().0 as usize;
    let name = [
        "Muharram",
        "Safar",
        "Rabi I",
        "Rabi II",
        "Jumada I",
        "Jumada II",
        "Rajab",
        "Sha'ban",
        "Ramadan",
        "Shawwal",
        "Dhu al-Qidah",
        "Dhu al-Hijjah",
    ][m as usize - 1];
    (day, format!("{y}-{m:02}"), format!("{day} {name} {y} AH"))
}
pub fn daily_surahs(day: usize) -> impl Iterator<Item = usize> {
    let [lo, hi] = PORTIONS[day - 1];
    std::iter::once(1).chain(lo..=hi)
}
pub fn daily_total(day: usize) -> usize {
    daily_surahs(day).map(|s| COUNTS[s - 1]).sum()
}
pub fn daily_index(day: usize, p: Place) -> Option<usize> {
    if !(1..=30).contains(&day) || !valid(p) {
        return None;
    }
    let mut index = p.1;
    for s in daily_surahs(day) {
        if s == p.0 {
            return Some(index);
        }
        index += COUNTS[s - 1];
    }
    None
}
pub fn portion(d: usize) -> String {
    let [a, b] = PORTIONS[d - 1];
    if a == b {
        format!("1 Al-Fatihah + {a}  {}", NAMES[a - 1])
    } else {
        format!(
            "1 Al-Fatihah + {a}-{b}  {} - {}",
            NAMES[a - 1],
            NAMES[b - 1]
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn corpus() {
        assert!(verify());
        for (i, &n) in COUNTS.iter().enumerate() {
            assert_eq!(opening(i + 1).is_empty(), matches!(i, 0 | 8));
            for a in 1..=n {
                for k in 0..3 {
                    assert!(!verse((i + 1, a), k).is_empty())
                }
            }
        }
        for q in ["mercy", "الرَّحْمَن", "bismillah"] {
            assert!(search(&fold(q)).next().is_some())
        }
        assert_eq!(jump("۲:٢٥٥", 1), Some((2, 255)));
        assert_eq!(jump("2:287", 1), None);
    }
    #[test]
    fn merge() {
        let mut s = State::default();
        let data=br#"{"format":"quran-reader-progress-v1","bookmarks":["2:255"],"months":{"1448-01":[1,2]}}"#;
        assert_eq!(s.merge(data).unwrap(), (1, 2));
        assert_eq!(s.merge(data).unwrap(), (0, 0));
        assert!(s
            .merge(
                br#"{"format":"quran-reader-progress-v1","bookmarks":["1:1","2:287"],"months":{}}"#
            )
            .is_err());
        assert_eq!(s.progress.bookmarks.len(), 1);
    }
}

#[cfg(test)]
#[test]
fn search_matches_folded_layers() {
    for q in [
        "a",
        "mercy",
        "aaaa",
        "the most",
        "لل",
        "الله",
        "الرحمن الرحيم",
        "an",
        "his mercy",
    ] {
        let q = fold(q);
        let mut hits = search(&q);
        for (i, &count) in COUNTS.iter().enumerate() {
            for a in 1..=count {
                let p = (i + 1, a);
                if let Some(k) = (0..3).find(|&k| fold(verse(p, k)).contains(&q)) {
                    assert_eq!(hits.next(), Some((p, k)), "{q}");
                }
            }
        }
        assert_eq!(hits.next(), None);
    }
}
