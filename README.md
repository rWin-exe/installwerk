<p align="center"><img src="assets/logo.svg" width="112" alt=""></p>

<h1 align="center">Installwerk</h1>

<p align="center">
  <img alt="Windows" src="https://img.shields.io/badge/Windows-6A8B16" />
  &nbsp;
  <img alt="macOS" src="https://img.shields.io/badge/macOS-8C64A1" />
  &nbsp;
  <img alt="Linux" src="https://img.shields.io/badge/Linux-F34B2A" />
  &nbsp;
  <img alt="FreeBSD" src="https://img.shields.io/badge/FreeBSD-C4824A" />
  &nbsp;
  <img alt="License: MIT" src="https://img.shields.io/badge/License-MIT-2A5EA7" />
</p>

<h4 align="center">Build installers for Windows, macOS, Linux and FreeBSD from one simple file, on any of the four systems.</h4>

<p align="center">
  <strong>English</strong> · <a href="README.de.md">Deutsch</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/studio-dark-en.png">
    <img src="docs/images/studio-light-en.png" alt="Installwerk Studio: settings at the left, the finished installer as live preview at the right">
  </picture>
</p>

## Download

| System | File on the [releases page](https://github.com/rWin-exe/installwerk/releases/latest) |
|---|---|
| Windows 10 and later | `Installwerk-Setup-…-windows-x64.exe`, or `arm64` for devices with an ARM processor |
| macOS 11 and later | `Installwerk-Setup-…-macos.dmg` |
| Linux since 2018 | `Installwerk-Setup-…-linux-x64.run` (or `arm64`), or one of the packages below |
| FreeBSD 14 and later | `Installwerk-Setup-…-freebsd-x64.run` (or `arm64`), or the package below |

The files are not signed yet, so the systems ask before they open them for the first time. On Windows, choose
*More info* and *Run anyway*; on macOS, *System Settings → Privacy & Security → Open Anyway*. On Linux and FreeBSD, the
`.run` file has to be allowed to run first, in its properties or with `chmod +x`.

There is a package for the package manager of your system as well:

| System | File | Install it in the folder with your downloads |
|---|---|---|
| Debian, Ubuntu, Linux Mint | `.deb` | `sudo apt install ./installwerk_*.deb` |
| Fedora, Red Hat | `.rpm` | `sudo dnf install ./installwerk-*.rpm` |
| openSUSE | `.rpm` | `sudo zypper install --allow-unsigned-rpm ./installwerk-*.rpm` |
| Arch Linux, Manjaro | `.pkg.tar.zst` | `sudo pacman -U installwerk-*.pkg.tar.zst` |
| Void Linux | `.xbps` | `xbps-rindex -a installwerk-*.xbps`, then `sudo xbps-install -R . installwerk` |
| Solus | `.eopkg` | `sudo eopkg install installwerk-*.eopkg` |
| PisiLinux | `.pisi` | `sudo pisi install installwerk-*.pisi` |
| Gentoo | `.gpkg.tar` | [three commands](docs/publishing.md#gentoo) |
| Slackware | `.txz` | as `root`: `upgradepkg --install-new installwerk-*.txz` |
| Alpine Linux | `.apk` | `sudo apk add --allow-untrusted ./installwerk-*.apk` |
| FreeBSD | `.pkg` | as `root`: `pkg install ./installwerk-*.pkg` |

## How it works

Open the Studio and choose the folder with your finished program. Name, version, main program and icon
are filled in as far as possible, and the preview at the right is the real installer: click through it,
change the colours, switch to another language or system. Then press *Build*.

Everything ends up in one readable file. Whoever prefers an editor writes it by hand; the Studio keeps
comments and layout as they are. A complete project:

```toml
[app]
name = "Acme Notes"
version = "1.4.0"
publisher = "Acme"
main = "notes"

[[files]]
from = "dist/{os}"
```

One command does the same as the button, for example in continuous integration:

```sh
installwerk build
```

The result is a finished installer for every system: a modern wizard in light and dark, a clean
uninstaller, upgrades in place, a silent mode for automation, and a text mode for servers. The same
project also becomes a portable archive, a disk image for macOS, an [MSI package](docs/msi.md) for companies, and
packages for Debian, Fedora, Arch Linux, Void Linux, Solus, PisiLinux, Gentoo, Slackware, Alpine Linux and
[FreeBSD](docs/freebsd.md).

<p align="center">
  <img src="docs/images/wizard-light-en.png" width="49%" alt="Choosing the installation folder, light theme">
  <img src="docs/images/wizard-dark-en.png" width="49%" alt="Choosing components, dark theme">
</p>

## Why another installer tool

- **Made for beginners.** Point it at your program folder; mistakes are explained, and most of them are
  fixed with one click.
- **Easy to move to.** `installwerk import` takes over scripts of Inno Setup and NSIS, and lists what needs your
  attention.
- **One project, four systems.** Build everything on the computer you already have.
- **At home everywhere.** The wizard and the Studio speak 44 languages and choose the one of the computer,
  Arabic, Persian, Hebrew and Urdu from right to left with a mirrored window.
- **Up to the finished download.** Signatures with any certificate, descriptions for package managers, and
  updates that installed programs load themselves, all with nothing but ordinary web space.
- **Leaves no mess.** Every change is recorded before it is made. A cancelled installation is rolled
  back completely, and uninstalling removes exactly what was installed. `installwerk test` proves it for your installer.
- **Small.** One self-contained program; nothing has to be installed on the target computer first.
- **Free.** MIT licence, no paid tiers, no locked features.

## Documents

- [Your first installer](docs/guide.md) – step by step
- [Moving from Inno Setup or NSIS](docs/moving.md) – turn an existing script into a project
- [Recipes](docs/recipes.md) – how to do common things, ready to be copied
- [Project file reference](docs/reference.md) – every setting
- [Publishing](docs/publishing.md) – forms, signatures, package managers and updates
- [FreeBSD](docs/freebsd.md) – what is different there
- [Command line of finished installers](docs/command-line.md) – silent installation and exit codes
- [Design decisions](docs/decisions.md) – why things are the way they are
- [Roadmap](ROADMAP.md) – goals, architecture and milestones
- [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [Changelog](CHANGELOG.md)

## Licence

[MIT](LICENSE). Installers you create with Installwerk are yours: distribute them under any terms you
like. The notice that the licence asks for is not required for the runtime inside your installers.
