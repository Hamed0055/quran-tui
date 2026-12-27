# Arch Linux packages

These recipes work directly from GitHub. They have not been submitted to the AUR. Choose one package.

| Directory | Installation |
| --- | --- |
| quran-tui | Compiles the tagged source using locked, vendored Rust dependencies |
| quran-tui-bin | Installs the prebuilt x86-64 executable and the same desktop launchers |

Install `base-devel` and `git`, then run as a regular user. Substitute `quran-tui` on the second line for a source build.

```sh
git clone https://github.com/Hamed0055/quran-tui.git
cd quran-tui/packaging/aur/quran-tui-bin
less PKGBUILD
makepkg -si
quran-tui --verify
quran-tui --tui 1:1 --english
```

Both variants use the same local profile. Install Kitty or Foot to use its launcher.

## Maintaining the recipes

Each package directory contains its own PKGBUILD, .SRCINFO and 0BSD packaging license. The application and assets retain their upstream licenses. For a new release, verify the archives, update the version and hashes, regenerate metadata with `makepkg --printsrcinfo > .SRCINFO` and test each package in a clean environment. If submitting to the AUR, check name availability again, use a reachable maintainer address and copy only the three files from each directory to its respective AUR repository.
