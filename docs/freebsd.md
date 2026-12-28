# FreeBSD

FreeBSD is a system of its own for Installwerk, just like Windows, macOS and Linux: you can work on it, and you can
build for it from any other system. It works with FreeBSD 14 and later, on Intel and AMD processors (`x64`) and on ARM
processors (`arm64`).

## Installing Installwerk

Either as a package, as `root`:

```sh
pkg install ./installwerk-1.2.0-freebsd-x64.pkg
```

Or with the installer, which needs no administrator rights:

```sh
chmod +x Installwerk-Setup-1.2.0-freebsd-x64.run
./Installwerk-Setup-1.2.0-freebsd-x64.run
```

Afterwards, *Installwerk* is in the menu of your desktop, and the command `installwerk` in the terminal.

## Building for FreeBSD

Programs for Linux are no programs for FreeBSD, so it has a folder of its own:

```text
dist/linux/notes
dist/freebsd/notes
```

```toml
[app]
name = "Acme Notes"
version = "1.4.0"
main = "notes"

[[files]]
from = "dist/{os}"

[build]
targets = ["linux-x64", "freebsd-x64", "freebsd-arm64"]
formats = ["installer", "portable", "pkg"]
```

`{os}` becomes `freebsd`. Wherever something differs from system to system, `freebsd` has its own place as well, for
example `main = { linux = "bin/notes", freebsd = "notes" }` or `only = "freebsd"`. Nothing that is meant for Linux is
used for FreeBSD. For a new project, the Studio and `installwerk new` recognise the programs and enter the right
systems.

| Form | What people get |
|---|---|
| `installer` | `Acme-Notes-Setup-1.4.0-freebsd-x64.run`, a single file with the same wizard as everywhere else |
| `portable` | An archive that only has to be unpacked |
| `pkg` | `acme-notes-1.4.0-freebsd-x64.pkg`, a package for the package manager. macOS uses the same ending for something else |

If your program can be built for FreeBSD from another system, everything can stay on one computer. Go and Rust can do
that, for example `GOOS=freebsd GOARCH=amd64 go build`.

## Where things go

On FreeBSD, everything that does not belong to the system itself is in `/usr/local`:

| Placeholder | For one person | For everyone, and in packages |
|---|---|---|
| `{programs}` | `~/.local/opt` | `/usr/local/lib` |
| `{config}` | `~/.config` | `/usr/local/etc` |
| `{data}` | `~/.local/share` | `/var/db` |
| `{bin}` | `~/.local/bin` | `/usr/local/bin` |

Entries in the menu, icons, file types and links work as on Linux, because the desktops are the same.

## Administrator rights

FreeBSD comes without `sudo`. For an installation for everyone, the installer uses whatever it finds: in the window the
dialog of the desktop (`pkexec`, a part of the package `polkit`), in the terminal `sudo` or `doas`. Without any of them,
start the installer as `root`.

## Background services

```toml
[install]
scope = "machine"

[[services]]
name = "acme-sync"
label = "Acme synchronisation"
program = "sync"
```

FreeBSD has no services for single users, so `scope = "machine"` is necessary. The service gets a script in
`/usr/local/etc/rc.d` and an entry in `/etc/rc.conf`, and it can be controlled like all others:

```sh
service acme-sync status
service acme-sync restart
```

Your program just runs in the foreground. If it ends, it is started again after a second, and whatever it writes is in
`/var/log/daemon.log` or `/var/log/messages`.

## Differences between package and installer

- **Services:** the installer starts them right away. `pkg` ends everything that a package has started, so a package
  only makes sure that they start together with the computer, and tells how to start them now.
- **Settings** (`keep = true`): `pkg` would delete changed files together with the program. That is why packages contain
  them as `settings.ini.sample`, as usual on FreeBSD, and create `settings.ini` from it. Upgrading and removing the
  package only touches that file if nobody has changed it.
- **Libraries:** `pkg install ./file.pkg` also installs the packages that contain the libraries your programs need.
  `pkg add` does not. Name further packages in the project:

  ```toml
  [requirements]
  pkg = ["ffmpeg"]
  ```

- **Commands:** `pkg add` does not tell a package that it replaces another version, so commands with `on` take that for
  a new installation. `pkg install` does.
- **Updates:** installed programs can [update themselves](publishing.md#updates) if they were installed with the
  installer. Packages are replaced with `pkg`.

## Oldest version

Installwerk finds out from your program which version of FreeBSD it needs. If that is not right, name it:

```toml
[requirements]
freebsd = "14.2"
```

Installers contain a small program of Installwerk, which needs FreeBSD 14.
