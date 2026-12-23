# Installwerk

**Build installers for Windows, macOS and Linux from one simple file, on any of the three systems.**

*[Deutsch](README.de.md)*

> **Status: early development.** The foundations are being built right now; there is nothing to
> download yet. The [roadmap](ROADMAP.md) shows what is finished and what comes next.

## What it will look like

A complete project:

```toml
[app]
name = "Acme Notes"
version = "1.4.0"
publisher = "Acme"
main = "notes"

[[files]]
from = "dist/{os}"
```

One command, or one click in the visual editor:

```sh
installwerk build
```

The result is a finished installer for every system: a modern wizard in light and dark, a clean
uninstaller, upgrades in place, a silent mode for automation, and a text mode for servers.

## Why another installer tool

- **Made for beginners.** Point it at your program folder and answer four questions.
- **One project, three systems.** Build everything on the computer you already have.
- **Leaves no mess.** Every change is recorded before it is made. A cancelled installation is rolled
  back completely, and uninstalling removes exactly what was installed.
- **Small.** One self-contained program; nothing has to be installed on the target computer first.
- **Free.** MIT licence, no paid tiers, no locked features.

## Documents

- [Roadmap](ROADMAP.md) – goals, architecture and milestones
- [Project file reference](docs/reference.md) – every setting
- [Command line of finished installers](docs/command-line.md) – silent installation and exit codes
- [Design decisions](docs/decisions.md) – why things are the way they are
- [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [Changelog](CHANGELOG.md)

## Licence

[MIT](LICENSE). Installers you create with Installwerk are yours: distribute them under any terms you
like. The notice that the licence asks for is not required for the runtime inside your installers.
