# Verse navigation measurements

Compared local release builds of 84c9031 and 3738589 on the same x86-64 machine. Both used the same Rust toolchain, default settings in fresh profiles and English enabled. The Linux pseudo-terminal reported 234 columns by 58 rows at 1872 by 1044 pixels. Starting at 46:12, each run sent 12 Down-equivalent J keys followed by 12 K keys twice. The test checked the header after every move.

| Renderer | Reader CPU time | Bytes sent during navigation | Peak reader RSS (KiB) |
| --- | ---: | ---: | ---: |
| Sixel before | 701.80 ms | 15,733,584 | 18,432 |
| Sixel after | 178.39 ms | 5,350,684 | 18,884 |
| Kitty before | 1,555.67 ms | 15,929,994 | 19,020 |
| Kitty after | 342.37 ms | 5,438,302 | 19,272 |

Values are medians of three runs. CPU includes startup, all 48 moves and exit. Output excludes startup and exit. The test measures the reader process and its terminal stream. It does not measure terminal emulator CPU, GPU use or perceived latency. Peak RSS varies between runs. The encoded line cache can now use up to 768 KiB, up from 256 KiB.

Run `python tests/navigation.py /path/to/before /path/to/after` with two release executables to repeat the comparison.
