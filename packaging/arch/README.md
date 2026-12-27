# Arch Linux on x86-64

Download the pacman package and SHA256SUMS from [the release](https://github.com/Hamed0055/quran-tui/releases/tag/v1.0.0). In the download directory run

```sh
sha256sum -c --ignore-missing SHA256SUMS
sudo pacman -U ./quran-tui-1.0.0-2-x86_64.pkg.tar.zst
quran-tui --verify
quran-tui --tui 1:1 --english
```

Install Kitty or Foot for the corresponding launcher. Use only one package at a time. The source recipe builds with Rust and the binary recipe installs the same executable. Both recipes are in [packaging/aur](https://github.com/Hamed0055/quran-tui/tree/main/packaging/aur) on main. Run `makepkg -si` inside your chosen recipe directory. For offline compilation, place the source and vendor archives beside the source PKGBUILD first and install its dependencies.
