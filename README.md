# Quran TUI

An offline Quran reader for Linux with Arabic on the right and English on the left, keyboard navigation, search, bookmarks and reading plans.

Read all 114 surahs and 6,236 verses offline. The reader includes Tanzil Arabic, Talal Itani's English translation and an optional Roman pronunciation guide. The [application code is MIT licensed](LICENSE). The [texts and fonts](assets/NOTICE.txt) have their own licenses.

[Install](#install) · [Reading plans](#reading-plans) · [Keyboard controls](#interactive-controls) · [Commands](#command-line) · [Settings](#settings) · [Backups](#saved-progress) · [Build](#build-verify-and-export)

## Install

**Latest source on x86-64 Linux.** Build from `main` for daily Al-Fatihah, per-day verse counters, resume and automatic completion. Install Git, Rust, Cargo and a C toolchain with static glibc first. On Arch Linux the build tools are available through `base-devel`, `git` and `rust`.

```bash
git clone https://github.com/Hamed0055/quran-tui.git
cd quran-tui
./run.sh install
~/.local/bin/quran-tui --verify
~/.local/bin/quran-tui --tui --today
```

Add `~/.local/bin` to your PATH to use the short commands below. To try the reader from the checkout without installing, run `./run.sh`. To update a clean checkout, run `git pull --ff-only` followed by `./run.sh install`.

**Arch Linux release.** The [prebuilt package](https://github.com/Hamed0055/quran-tui/releases/latest) and [two makepkg recipes](packaging/aur/README.md) currently target 1.1.0, which predates the daily plan changes above. Choose `quran-tui` to compile that release or `quran-tui-bin` to install its prebuilt executable. Both recipes are hosted here on GitHub. See the [Arch installation and checksum instructions](packaging/arch/README.md). If you have both a local build and a system package, use `type -a quran-tui` to check which one runs first.

## Run

The Linux x86-64 executable is called `quran`. Copy it anywhere and make it executable. It statically links the runtime and embeds all three text editions, the search index, calendar data, four fonts and license notices. It requires a compatible Linux kernel and a terminal for interactive use. No package manager, shell, external font, network service or language runtime is needed by the binary.

```bash
chmod +x ./quran
./quran --verify
./quran
./quran --tui 2:255 --all
```

Kitty is recommended. To open a new Kitty window from the directory containing the executable, run `kitty "$PWD/quran" --tui 2:255 --all`. The terminal menu entries are **Quran Reader (Kitty)** and **Quran Reader (Foot)**.

## Dedicated terminal launchers

Run `./run.sh install` or `./run.sh install-menu` to install the current build as `~/.local/bin/quran-minimal-cli` with its own icon and a maximized menu entry for each installed terminal. Use `quran-kitty` or `quran-foot` from a shell, optionally followed by a reference and reading options, such as `quran-foot 2:255 --english`. Foot requires Wayland. Run `quran-tui` in the current terminal. Both `quran-tui` and `quran` point to the same executable and accept all CLI options. The launchers share the reader profile and leave the terminal configurations intact.

## Side-by-side reading

Run `./quran --tui 1:1 --english` to open Al-Fatihah in the bilingual view. New profiles start with English enabled. Existing profiles retain their preferences. Press E to switch English on or off. When English is visible and each column has at least 40 cells, English appears on the left and Arabic on the right. The highlighted row is the active verse. Press R to include transliteration below the translation. Narrow displays stack the layers, and hiding English restores centered Arabic. The grouped keyboard controls work in both layouts.

## Reading plans

### Daily reading

| Goal | Keys |
|---|---|
| Start today's portion from Al-Fatihah | **T** |
| Start a different day | **P**, choose a day, then **Enter** |
| Start at a specific surah | **P**, choose a day, use **Left / Right**, then **Enter** |
| Resume a saved day | **P**, choose a day, then **R** |
| Move through the daily sequence | **J / K** by verse or **Right / Left** by surah |
| Mark the day done early | **D**, or **Enter** on the final surah |
| Leave without marking the day complete | **X** |

Each day begins with all seven verses of Al-Fatihah, followed by the assigned surahs. The counter shows the current verse and total for the day. For example, Day 1 goes from `1-293` at Al-Fatihah 1 to `8-293` at Al-Baqarah 1. The progress bar follows the same count. J and K cross surah boundaries within a portion. Selecting the last verse marks the day complete, including when using End or jumping directly to it.

Opening the reader without a reference resumes the active portion. Each day's position is saved locally for the current Hijri month. Exports retain bookmarks and completed days. Printing `--today` always starts with Al-Fatihah and leaves progress unchanged.

Completing a portion shows its surah range and your monthly count. A check mark stays in the header when you read a completed portion outside plan mode. Use P and Space to reopen a day.

The plan uses the Umm al-Qura calendar in Riyadh time. Adjust the date by up to two days in Settings. Day 30 stays separate in a 29-day month. In the plan list, `0-293` means the day has not been started. The first number tracks the current position, so going back or jumping ahead changes it.

### Friday reading

Press **V** to choose Al-Kahf, Ya-Sin or Al-Mulk, or run `quran --tui --friday` to start at Al-Kahf. **Enter** or **D** marks the current surah and moves to the next unfinished one. Finishing all three restores your ordinary place, including a daily portion you paused. **X** returns early. Friday marks reset at midnight in Riyadh.

## Command line

Use `quran` or `quran-tui` interchangeably after installation. A bare number selects a verse in the current surah. Use `--surah` for a whole chapter. Add `--tui` to open a reference interactively. For printed output, `-e` adds English, `-r` adds transliteration and `--all` includes both. Quote multiword search phrases.

```bash
quran --help
quran --version
quran 2:255
quran --tui --surah 18
quran --tui --renderer sixel 2:255
quran ٢:٢٥٥ --english --transliteration
quran --surah 18 --all
quran --search "the heavens"
quran --search "الرحمن"
quran --list
quran --today
quran --plan
quran --friday
quran --tui --today
quran --tui --friday
quran --bookmark 2:255
quran --bookmarks
quran --export progress.json
quran --import progress.json
quran --sources
```

CLI output is logical-order UTF-8, suitable for copying and pipes. Viewing it depends on the text renderer. Use the interactive graphical modes for reliable Arabic shaping. Printing a verse or portion does not change your saved place. `--bookmark` toggles a mark. `--export` requires a new file.

## Interactive controls

| Key | Action |
|---|---|
| / | Find a surah by Arabic or English name or number |
| S | Search all three layers, ignoring case and vocalization. Arrow keys select a result and Enter opens it. |
| G or Ctrl+K | Jump by verse or surah:ayah. Western, Arabic and Persian digits work. |
| J / K or Down / Up | Move the highlight to the next or previous verse. In paired rows, the page stays still until you reach its edge. |
| Left / Right or [ / ] | Previous / next surah in the sequence |
| Space or PgDn / Backspace or PgUp | Next / previous screen, including long verses |
| Home / End | First / last verse or list entry |
| E / R | Toggle English translation / pronunciation |
| B / M | Toggle bookmark / open bookmarks. In bookmarks, B or Delete removes a mark, E exports, I imports. |
| T / P | Start today's portion / open all 30 days. In the plan, Enter starts the selected surah, R resumes the saved verse, Space toggles completion and Left / Right picks a surah. |
| V | Start Friday reading from any of the three surahs |
| Enter | Advance within the daily portion or complete it on its last surah. On Friday, mark the current surah and continue. |
| D | Mark the whole active day done, even mid-portion. On Friday, mark only the current surah and continue. |
| X | Exit the plan or return to regular reading from Friday mode |
| A | Toggle automatic column width and your last fixed width |
| Tab | Cycle through additional groups of shortcuts when space is limited |
| F | Focus mode |
| Comma | Settings. Use arrows to adjust and 0 to reset appearance. |
| + / - | Adjust Arabic size |
| ? / L | Key reference and pronunciation guide / source notices |
| Esc / Q | Leave a panel or focus mode / quit from the reader |
| Ctrl+C | Quit from any screen |

In search, jump, library and file prompts, type or paste text, use Backspace to erase a character and Ctrl+U to clear the field. Press Enter to confirm or Esc to cancel.

The controls are keyboard-only. Each key is paired with its action at the bottom. Dimmed shortcuts are unavailable at the current position. The reader reflows when the terminal changes size. Automatic sizing expands the column on wide screens and preserves margins on small ones. The previous default of 820 pixels now uses auto sizing. Other saved widths remain fixed until you press A. Adjusting the column width in Settings switches to fixed sizing.

## Settings

Press **,** to open Settings. Move between options with Up and Down. Left and Right change the selected value. Press **0** to reset reading preferences while preserving the Hijri date adjustment.

| Setting | Choices |
|---|---|
| Theme | Modus Operandi, Calm light or Night |
| Arabic font | Noto Kufi Arabic, Kawkab Mono, Noto Sans Arabic, Cascadia Mono, Noto Naskh Arabic, IBM Plex Sans Arabic, DejaVu Sans or System Arabic |
| Arabic size and line spacing | 19 to 46 pixels and 1.50 to 2.80 spacing |
| Column width | Automatic or 560 to 1400 pixels per column, limited by the window |
| English | JetBrains Mono at 12 to 22 pixels or the terminal's font |
| Arabic layout | Verse by verse or continuous Arabic |
| Hijri adjustment | From two days earlier to two days later |
| Renderer | Kitty graphics, Sixel or terminal text for the current session |

## Arabic rendering

The minimum window is 38 columns by 12 rows. Use `--renderer auto`, `kitty`, `sixel` or `text`. Kitty uses the graphics protocol. Konsole and Foot use Sixel. Other terminals, including unrecognized multiplexers, default to text. A terminal must support the selected protocol. The text mode relies on the terminal for fonts, shaping, direction and diacritics. No application can guarantee those features in every plain-text terminal.

The graphical renderer shapes Arabic right to left with Rustybuzz, uses the glyph offsets and ink bounds for vowel marks, and draws the outlines directly. Quranic pause signs wrap with their preceding words. The source text is kept separate from normalized search data. New profiles use Noto Kufi Arabic at 22 pixels, line spacing 1.70 and JetBrains Mono at 13 pixels. Single-column reading lines are centered by their ink bounds. Kawkab Mono and Noto Sans Arabic are also bundled. Noto Kufi Arabic supplies missing Quranic pause signs. Existing profiles keep their typography. Use the comma key to change it in Settings. Optional local fonts are used when available and fall back to embedded fonts for missing characters. The System Arabic choice accepts a local font path in `QURAN_ARABIC_FONT`. Continuous Arabic switches to rows while English or pronunciation is displayed. The pronunciation guide is approximate.

## Saved progress

The TUI keeps its own state under `$XDG_DATA_HOME/org.offline.QuranReader.Tui` (default `~/.local/share/org.offline.QuranReader.Tui`). One writer holds the profile lock at a time. Close the TUI before using CLI commands that modify progress. Settings, the current verse and Friday marks stay local. Bookmarks and monthly completions merge using the desktop reader's `quran-reader-progress-v1` format. Existing desktop and older terminal reader files are left untouched.

## Build, verify and export

Use a current stable Rust toolchain (1.89 or newer), Cargo, a C linker and static glibc development archives on x86-64 Linux. Cargo downloads locked dependencies on the first build unless cached. Tests also use Bash, binutils and standard Unix utilities. Open this folder in Code - OSS for the included tasks.

```bash
./run.sh build
./run.sh test
./run.sh install
./run.sh export
(cd dist && sha256sum -c quran.sha256)
```

Installation creates both command links and menu entries for installed terminals. It stops if another program already owns either command. Export produces `dist/quran` and its checksum. The repository intentionally excludes generated binaries.

The build verifies canonical SHA-256 fingerprints for the Tanzil Arabic, Talal Itani English and Roman transliteration editions. It creates an immutable UTF-8 table with direct verse offsets and precomputed search keys. `--verify` checks the embedded table and offsets. If verification fails, replace the binary with a known-good copy or rebuild from verified source. The tests check all 6,236 numbered verses, glyph coverage, RTL clusters, long-verse paging, navigation, separate reading sequences, backup merging and CLI round trips.

Arabic text © [Tanzil Project](https://tanzil.net). English translation by Talal Itani, [ClearQuran](https://clearquran.com). Roman transliteration by [Risan and quran-json contributors](https://quran-json.risanb.com/#transliteration). Modus Operandi palette by Protesilaos Stavrou. See [original notices and licenses](assets/NOTICE.txt).

## Smaller build and offline validation

The default build includes keyboard navigation, automatic width, graphics and all CLI commands. To build the commands alone without terminal or font dependencies, run the following from the source directory.

```bash
cargo build --locked --profile cli --no-default-features
cp target/x86_64-unknown-linux-gnu/cli/quran ./quran-cli
./quran-cli --verify
```

The CLI profile uses abort on panic. Use the regular release profile for the interactive build so terminal cleanup can run during unwinding. Both variants use the same local profile. Read-only lookup and search do not require a profile. Use a separate XDG_DATA_HOME when testing state changes.

For an offline rebuild, download the matching source and vendor archives from the same [release](https://github.com/Hamed0055/quran-tui/releases). Verify both against `SHA256SUMS`. Extract the source, then extract the vendor archive inside the source directory so that `vendor/` sits beside `Cargo.toml`. Keep the target settings in `.cargo/config.toml`.

```bash
cargo --config offline.toml build --frozen --release
cargo --config offline.toml build --frozen --profile cli --no-default-features
cargo --config offline.toml test --frozen --release
python3 tests/terminal.py target/x86_64-unknown-linux-gnu/release/quran
```

The PTY test uses Python's standard library. Neither executable needs Python. Automatic width caps a single column at 1400 pixels and a bilingual pair at 2100 pixels. Fixed width applies to each column. Press A to switch between automatic and fixed width. The grouped footer uses Tab for overflow on narrow displays.

## Performance

The reader caches wrapped lines and rendered text. Moving between visible verses updates the affected rows. The [navigation benchmark](NAVIGATION.md) reports reader CPU time, terminal traffic and peak memory across 48 moves in Kitty and Sixel modes. To compare two full builds, run `python3 tests/navigation.py /path/to/before /path/to/after`.

## Licensing

The original application code is [MIT licensed](LICENSE). The bundled texts and fonts retain their [separate terms and attribution](assets/NOTICE.txt).
