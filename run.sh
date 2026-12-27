#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "$(realpath -- "${BASH_SOURCE[0]}")")"
export CARGO_TARGET_DIR="$PWD/target"
bin="$CARGO_TARGET_DIR/x86_64-unknown-linux-gnu/release/quran"
mode=${1:-run}
case "$mode" in
    test) exec ./tests/check.sh ;;
    run | build | install | install-menu | export) ;;
    *)
        echo 'Usage: ./run.sh [run|build|install|install-menu|export|test]' >&2
        exit 2
        ;;
esac
cargo build --locked --release
case "$mode" in
    build) exit 0 ;;
    run) exec "$bin" ;;
    install | install-menu)
        data="${XDG_DATA_HOME:-$HOME/.local/share}"
        menu="$data/applications"
        icons="$data/icons/hicolor/512x512/apps"
        commands="$HOME/.local/bin"
        terminals=()
        for term in kitty foot; do
            if command -v "$term" >/dev/null; then terminals+=("$term"); fi
        done
        for name in quran quran-tui; do
            link="$commands/$name"
            if [[ -e "$link" || -L "$link" ]] && [[ $(readlink "$link" || true) != quran-minimal-cli ]]; then
                echo "Cannot install over existing command: $link" >&2
                exit 1
            fi
        done
        mkdir -p "$commands" "$menu" "$icons"
        install -m755 "$bin" "$commands/quran-minimal-cli"
        for name in quran quran-tui; do
            if [[ ! -L "$commands/$name" ]]; then ln -s quran-minimal-cli "$commands/$name"; fi
        done
        echo "Installed $commands/quran-tui and $commands/quran"
        for term in "${terminals[@]}"; do
            id="org.offline.QuranReader.${term^}"
            entry="$menu/$id.desktop"
            install -m644 assets/quran-reader.png "$icons/$id.png"
            install -m755 launch-terminal "$commands/quran-$term"
            cat >"$entry" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Quran Reader (${term^})
Comment=Offline Arabic and English reading in ${term^}
Exec="$commands/quran-$term"
TryExec=$term
Icon=$id
StartupWMClass=$id
Terminal=false
Categories=Education;Literature;
Keywords=Quran;Arabic;English;Reading;${term^};
DESKTOP
            if command -v desktop-file-validate >/dev/null; then desktop-file-validate "$entry"; fi
            echo "Installed $entry"
        done
        if command -v update-desktop-database >/dev/null; then update-desktop-database "$menu"; fi
        ;;
    export)
        mkdir -p dist
        install -m755 "$bin" dist/quran
        (cd dist && sha256sum quran >quran.sha256)
        ;;
esac
