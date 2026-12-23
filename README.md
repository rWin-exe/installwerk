<p align="center"><img src="assets/logo.svg" width="112" alt=""></p>

# Installwerk

**Build installers for Windows, macOS and Linux from one simple file, on any of the three systems.**

*[Deutsch](README.de.md)*

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/studio-dark-en.png">
    <img src="docs/images/studio-light-en.png" alt="Installwerk Studio: settings at the left, the finished installer as live preview at the right">
  </picture>
</p>

> **Status: early development.** All features planned for version 1.0 work on Windows, macOS and Linux,
> but there is no release to download yet. The [roadmap](ROADMAP.md) shows what is finished and what comes
> next.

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
project also becomes a portable archive, a disk image for macOS, and a `.deb` or `.rpm` package.

<p align="center">
  <img src="docs/images/wizard-light-en.png" width="49%" alt="Choosing the installation folder, light theme">
  <img src="docs/images/wizard-dark-en.png" width="49%" alt="Choosing components, dark theme">
</p>

## Why another installer tool

- **Made for beginners.** Point it at your program folder; mistakes are explained, and most of them are
  fixed with one click.
- **One project, three systems.** Build everything on the computer you already have.
- **At home everywhere.** The wizard speaks 23 languages and chooses the one of the computer.
- **Up to the finished download.** Signatures with any certificate, descriptions for package managers, and
  updates that installed programs load themselves, all with nothing but ordinary web space.
- **Leaves no mess.** Every change is recorded before it is made. A cancelled installation is rolled
  back completely, and uninstalling removes exactly what was installed.
- **Small.** One self-contained program; nothing has to be installed on the target computer first.
- **Free.** MIT licence, no paid tiers, no locked features.

## Documents

- [Your first installer](docs/guide.md) – step by step
- [Recipes](docs/recipes.md) – how to do common things, ready to be copied
- [Project file reference](docs/reference.md) – every setting
- [Publishing](docs/publishing.md) – forms, signatures, package managers and updates
- [Command line of finished installers](docs/command-line.md) – silent installation and exit codes
- [Design decisions](docs/decisions.md) – why things are the way they are
- [Roadmap](ROADMAP.md) – goals, architecture and milestones
- [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [Changelog](CHANGELOG.md)

## Licence

[MIT](LICENSE). Installers you create with Installwerk are yours: distribute them under any terms you
like. The notice that the licence asks for is not required for the runtime inside your installers.
