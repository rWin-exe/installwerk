# Recipes

Short answers to common questions, ready to be copied into `installwerk.toml`. Everything can also be set in the
Studio. All settings are described in the [reference](reference.md).

## Files

**Leave something out**

```toml
[[files]]
from = "dist"
exclude = ["*.pdb", "logs/**"]
```

**Install settings that belong to the user.** They are never overwritten, and people are asked before they are
deleted.

```toml
[[files]]
from = "defaults/settings.ini"
to = "{config}/Acme Notes"
keep = true
```

**Files for a single system**

```toml
[[files]]
from = "extras/shell-extension.dll"
only = "windows"
```

**Let people choose parts of the program**

```toml
[[components]]
id = "manual"
name = { en = "Manual", de = "Handbuch" }
description = { en = "Can be read without an internet connection", de = "Ohne Internetverbindung lesbar" }

[[files]]
from = "manual"
to = "{app}/manual"
component = "manual"
```

## Integration

**Offer an icon on the desktop**

```toml
[shortcuts]
desktop = "optional"    # "suggested" ticks it beforehand
```

**Open files with the program**

```toml
[[file_types]]
extension = "note"
name = { en = "Acme note", de = "Acme-Notiz" }
```

**Start from the terminal**

```toml
[environment]
commands = ["notes"]
```

**Run in the background, even if nobody is logged in**

```toml
[install]
scope = "machine"

[[services]]
name = "acme-sync"
label = "Acme synchronisation"
program = "sync"
args = ["--quiet"]
```

Every system has services of its own, and this becomes one of them.
[More about those of FreeBSD](freebsd.md#background-services).

**Run a command after copying the files**

```toml
[[commands]]
run = "{app}/notes"
args = ["--create-database"]
undo = { run = "{app}/notes", args = ["--delete-database"] }
```

**Delete the data of the program only if people want that.** The uninstaller asks about settings anyway, and passes
the answer on: `{delete_settings}` becomes `true` or `false`.

```toml
[[commands]]
run = "{app}/notes"
args = ["--set-up"]
undo = { run = "{app}/notes", args = ["--clean-up", "--delete-data={delete_settings}"] }
```

**Run a command only for a new installation or only for an upgrade.** Without `on`, it runs every time, also for a
repair.

```toml
[[commands]]
run = "{app}/notes"
args = ["--first-run"]
on = "install"
```

**Open your file types and links on macOS as well.** Nothing extra is needed in the project: Installwerk adds
`file_types` and `links` to the `Info.plist` of the application bundle. A bundle that is already signed keeps
its signature and is not changed; add the entries before signing it then. The application is the same for everybody, so
`component` and `option` only work there if the whole application depends on them.

**Tell people why a command has failed.** The installer shows what the command writes to its error output, as
UTF-8, and undoes everything.

**Ask for a restart of the computer.** On Windows, the command ends with the result 3010. On Debian, Ubuntu and
their relatives, it creates the file `/run/reboot-required`.

## Requirements

**Install .NET or the Visual C++ runtime if it is missing**

```toml
[requirements]
windows = "10 22H2"
software = ["vcredist", "dotnet-desktop-10"]
```

**Bring a driver or another program along**

```toml
[[software]]
name = "Acme driver"
from = "drivers/setup.exe"
args = ["/quiet"]
found = { registry = 'HKLM\Software\Acme\Driver\Version', version = "2.1" }
```

**Name packages that a package manager has to install as well.** The libraries of your programs are found
automatically.

```toml
[requirements]
deb = ["ffmpeg"]
pacman = ["ffmpeg"]
pkg = ["ffmpeg"]    # FreeBSD
```

## Questions of your own

```toml
[[pages]]
title = { en = "Your server", de = "Dein Server" }

[[pages.fields]]
id = "address"
label = { en = "Address", de = "Adresse" }
default = "localhost"
required = true

[[pages.fields]]
id = "port"
label = "Port"
type = "number"
default = 8080
min = 1
max = 65535

[[files]]
from = "templates/server.json"
to = "{app}"
fill = true
```

The template `server.json` contains the names of the answers. Quotes and backslashes are written as the format of
the file needs them.

```json
{ "address": "{answer:address}", "port": {answer:port} }
```

## Look

```toml
[design]
theme = "auto"
accent = "#0d9488"
banner = "assets/banner.png"
style = "express"            # a single page instead of several
languages = ["en", "de", "fr"]
```

**Say something in other words**

```toml
[texts.en]
welcome_text = "Good to see you. {name} {version} takes a minute to install."
```

`installwerk texts en` lists all texts.

## Building

**Take the version from the build**

```toml
[app]
name = "Acme Notes"
version = "{env:VERSION}"
```

**Build packages for package managers as well**

```toml
[build]
targets = ["linux-x64", "freebsd-x64"]
formats = ["installer", "deb", "rpm", "pacman", "xbps", "eopkg", "pisi", "gpkg", "slackware", "pkg"]
```

[Which package is for whom](publishing.md#packages), and how people install them.

**Build with every push on GitHub**

```yaml
- uses: rWin-exe/installwerk@v1
  env:
    VERSION: 1.4.0
  with:
    project: .
```

**Try the finished installer there as well.** The step fails if something is left behind after uninstalling. Installers
for other systems are skipped.

```yaml
- run: installwerk test out/*.run
```

**Install on many computers without questions**

```sh
Acme-Notes-Setup-1.4.0-windows-x64.exe --silent --scope machine --components "+manual"
```

[More about this](command-line.md), including files with prepared answers. Companies with Windows often prefer
[MSI packages](msi.md), which group policies and similar tools distribute.
