use super::*;
pub(super) fn print_command(
    action: &str,
    value: &str,
    p: Place,
    en: bool,
    roman: bool,
    mut st: State,
) -> Result<()> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    let mut print = |p| -> Result<()> {
        writeln!(out, "{}  {}", key(p), verse(p, 0))?;
        if roman {
            writeln!(out, "{}", verse(p, 2))?
        }
        if en {
            writeln!(out, "{}", verse(p, 1))?
        }
        Ok(())
    };
    match action {
        "verse" => print(p)?,
        "--list" => {
            for i in 0..114 {
                writeln!(
                    out,
                    "{:3}  {:18}  {:3}  {}",
                    i + 1,
                    NAMES[i],
                    COUNTS[i],
                    arabic(i + 1)
                )?
            }
        }
        "--search" => {
            let query = fold(value);
            ensure!(!query.is_empty(), "Enter a search phrase");
            for (p, k) in search(&query) {
                writeln!(out, "{}  {}  {}", key(p), NAMES[p.0 - 1], verse(p, k))?
            }
        }
        "--bookmark" => {
            let k = key(jump(value, 0).ok_or_else(|| anyhow::anyhow!("Invalid reference"))?);
            let removed = st.progress.bookmarks.remove(&k);
            if !removed {
                st.progress.bookmarks.insert(k.clone());
            }
            st.save()?;
            writeln!(out, "{} {k}", if removed { "Removed" } else { "Saved" })?
        }
        "--bookmarks" => {
            let mut marks = st
                .progress
                .bookmarks
                .iter()
                .filter_map(|k| parse_key(k))
                .collect::<Vec<_>>();
            marks.sort();
            for mark in marks {
                print(mark)?
            }
        }
        "--export" | "--import" => {
            writeln!(out, "{}", backup(&mut st, value, action == "--export")?)?
        }
        "--plan" => {
            let (d, m, date) = hijri(st.options.offset);
            writeln!(out, "{date}")?;
            for day in 1..=30 {
                let done = st
                    .progress
                    .months
                    .get(&m)
                    .is_some_and(|set| set.contains(&day));
                writeln!(
                    out,
                    "{} {day:2} [{}] {}",
                    if d == day { ">" } else { " " },
                    if done { "x" } else { " " },
                    portion(day)
                )?
            }
        }
        _ => {
            let chapters = match action {
                "--today" => {
                    let [lo, hi] = PORTIONS[hijri(st.options.offset).0 - 1];
                    (lo..=hi).collect()
                }
                "--friday" => FRIDAY.to_vec(),
                _ => vec![p.0],
            };
            for s in chapters {
                writeln!(out, "{}  {}  {}", s, NAMES[s - 1], arabic(s))?;
                if !opening(s).is_empty() {
                    writeln!(out, "{}", opening(s))?
                }
                for a in 1..=COUNTS[s - 1] {
                    writeln!(out, "{s}:{a}  {}", verse((s, a), 0))?;
                    if roman {
                        writeln!(out, "{}", verse((s, a), 2))?
                    }
                    if en {
                        writeln!(out, "{}", verse((s, a), 1))?
                    }
                }
            }
        }
    }
    out.flush()?;
    Ok(())
}
