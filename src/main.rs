mod fold;
mod model;
mod output;
mod reference;
#[cfg(feature = "tui")]
mod render;
#[cfg(feature = "tui")]
mod tui;
use anyhow::{bail, ensure, Result};
use model::*;
use reference::*;
#[cfg(feature = "tui")]
use render::Mode;
use std::{
    fs,
    io::{self, Write},
    path::Path,
};
const HELP: &str = "Quran Reader   |   Offline Linux edition

quran                          Resume interactive reading
quran 2:255 [--english] [--transliteration]
quran --surah 18               Print a chapter
quran --search WORDS           Search Arabic, English and pronunciation
quran --today | --friday       Print the daily or Friday portion
quran --plan | --list          Show monthly progress or library
quran --bookmarks              List saved verses
quran --bookmark 2:255         Toggle a saved verse
quran --export FILE            Export progress to a new JSON file
quran --import FILE            Validate and merge progress
quran --tui [2:255] [--today | --friday] [--renderer auto|kitty|sixel|text]
quran --verify | --sources     Verify corpus integrity or show credits

Use --all to print all three layers. Press ? in the reader for controls.";
fn main() {
    if let Err(e) = run() {
        if e.downcast_ref::<io::Error>()
            .is_some_and(|e| e.kind() == io::ErrorKind::BrokenPipe)
        {
            return;
        }
        eprintln!("quran: {e:#}");
        std::process::exit(1)
    }
}
fn run() -> Result<()> {
    let mut args = std::env::args().skip(1).peekable();
    #[cfg(feature = "tui")]
    let mut interactive = args.peek().is_none();
    let mut action = String::new();
    let mut value = String::new();
    let mut en = false;
    let mut roman = false;
    #[cfg(feature = "tui")]
    let mut mode = None;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--help" | "-h" => {
                for line in HELP.lines() {
                    if !cfg!(feature = "tui")
                        && (line.contains("interactive") || line.starts_with("quran --tui"))
                    {
                        continue;
                    }
                    writeln!(
                        io::stdout(),
                        "{}",
                        if cfg!(feature = "tui") {
                            line
                        } else {
                            line.split(". Press").next().unwrap()
                        }
                    )?;
                }
                return Ok(());
            }
            "--version" => {
                writeln!(io::stdout(), "quran {}", env!("CARGO_PKG_VERSION"))?;
                return Ok(());
            }
            "--verify" => {
                ensure!(verify(), "Embedded data verification failed");
                writeln!(
                    io::stdout(),
                    "Verified 114 surahs, 6236 verses, three layers and search index."
                )?;
                return Ok(());
            }
            "--sources" => {
                write!(io::stdout(), "{}", include_str!("../assets/NOTICE.txt"))?;
                return Ok(());
            }
            #[cfg(feature = "tui")]
            "--tui" => interactive = true,
            #[cfg(feature = "tui")]
            "--renderer" => {
                mode = Some(Mode::parse(
                    &args
                        .next()
                        .ok_or_else(|| anyhow::anyhow!("Missing renderer"))?,
                )?);
                interactive = true
            }
            "--english" | "-e" => en = true,
            "--transliteration" | "-r" => roman = true,
            "--all" => {
                en = true;
                roman = true
            }
            _ => {
                ensure!(
                    action.is_empty(),
                    "Choose one command. Quote phrases with spaces."
                );
                match a.as_str() {
                    "--surah" | "--search" | "--bookmark" | "--import" | "--export" => {
                        value = args
                            .next()
                            .ok_or_else(|| anyhow::anyhow!("Missing value for {a}"))?;
                        action = a
                    }
                    "--today" | "--friday" | "--bookmarks" | "--plan" | "--list" => action = a,
                    _ if !a.starts_with('-') => {
                        action = "verse".into();
                        value = a
                    }
                    _ => bail!("Unknown option {a}. See --help"),
                }
            }
        }
    }
    #[cfg(feature = "tui")]
    if action.is_empty() {
        interactive = true
    }
    #[cfg(not(feature = "tui"))]
    let interactive = false;
    #[cfg(not(feature = "tui"))]
    ensure!(!action.is_empty(), "Choose a command. See --help");
    let writes = interactive || matches!(action.as_str(), "--import" | "--bookmark");
    let _lock = if writes {
        fs::create_dir_all(dir())?;
        let f = fs::File::create(dir().join("reader.lock"))?;
        f.try_lock().map_err(|_| {
            anyhow::anyhow!("Close the other interactive reader before changing progress")
        })?;
        Some(f)
    } else {
        None
    };
    let st = if writes
        || matches!(
            action.as_str(),
            "--plan" | "--today" | "--bookmarks" | "--export"
        ) {
        State::load()?
    } else {
        State::default()
    };
    let mut p = st.place;
    if action == "verse" {
        p = jump(&value, p.0).ok_or_else(|| anyhow::anyhow!("Enter a valid surah:ayah"))?
    }
    if action == "--surah" {
        p = jump(&format!("{}:1", value), 0).ok_or_else(|| anyhow::anyhow!("Invalid surah"))?
    }
    #[cfg(feature = "tui")]
    if interactive {
        ensure!(
            io::IsTerminal::is_terminal(&io::stdin()) && io::IsTerminal::is_terminal(&io::stdout()),
            "Open a terminal or use a CLI command. See --help"
        );
        ensure!(
            matches!(
                action.as_str(),
                "" | "verse" | "--surah" | "--today" | "--friday"
            ),
            "Use --tui with a verse, surah, --today or --friday"
        );
        let mut st = st;
        st.options.english |= en;
        st.options.roman |= roman;
        st.place = p;
        return tui::run(st, mode.unwrap_or_else(Mode::detect), &action);
    }
    output::print_command(&action, &value, p, en, roman, st)
}
fn backup(st: &mut State, name: &str, export: bool) -> Result<String> {
    let path = Path::new(name);
    if export {
        let mut file = fs::File::create_new(path)?;
        serde_json::to_writer_pretty(&mut file, &st.progress)?;
        file.sync_all()?;
        Ok("Progress exported".into())
    } else {
        ensure!(
            path.is_file() && path.metadata()?.len() <= 2_000_000,
            "Select a JSON file under 2 MB"
        );
        let (a, b) = st.merge(&fs::read(path)?)?;
        st.save()?;
        Ok(format!("Merged {a} bookmarks and {b} days"))
    }
}
