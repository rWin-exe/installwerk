# Your first installer

You need the finished program: everything that has to be on another computer, in one folder. Source code is not
needed.

| Made with | The folder |
|---|---|
| .NET | what `dotnet publish -c Release -r win-x64 --self-contained` creates |
| Electron | the unpacked application, for example `dist/win-unpacked` |
| Flutter | `build/windows/x64/runner/Release` and its counterparts |
| Go, Rust, C++ | a folder with the program and the files it needs |
| Java | what `jpackage --type app-image` creates |
| Python | what PyInstaller creates in `dist`, as folder instead of a single file |
| Qt | the folder after `windeployqt`, `macdeployqt` or a similar tool |

## With the Studio

1. **Choose the folder.** Start the Studio and select the folder with your program. The folder of your project
   is fine as well; Installwerk knows where the usual tools put their results. Name, version, main program, icon
   and licence are filled in as far as they can be found.
2. **Look at the preview.** At the right is the real installer. Click through it, switch to another language,
   to the dark theme or to another system.
3. **Fill in what is missing.** Whatever needs your attention is listed at the bottom. A click leads to the
   right place, and many things can be fixed with one more click.
4. **Try it.** *Test* builds the installer for your own system and starts it.
5. **Build.** The finished files are in the folder `out`.

<img src="images/studio-light-en.png" alt="The Studio: settings at the left, the finished installer as preview at the right">

## With a text editor

```sh
installwerk new dist
```

looks at the folder `dist`, asks a few questions and writes `installwerk.toml`:

```toml
[app]
id = "acme.acme-notes"
name = "Acme Notes"
version = "1.4.0"
publisher = "Acme"
main = "notes"

[[files]]
from = "dist"
```

If you have a script for Inno Setup or NSIS already, `installwerk import setup.iss` turns it into a project:
[Moving](moving.md) explains what to expect.

`installwerk check` looks for mistakes, `installwerk build` creates the installer. Editors that know TOML offer
suggestions and explanations if the first line of the file is

```toml
#:schema https://raw.githubusercontent.com/rWin-exe/installwerk/main/schema/installwerk.schema.json
```

Your shell can complete the commands of `installwerk`, and there is a manual page about all of them:

```sh
installwerk completions bash > ~/.local/share/bash-completion/completions/installwerk
installwerk man > installwerk.1 && man ./installwerk.1
```

## For several systems

Every system needs programs of its own, but one project is enough. Put them into a folder for each system:

```text
dist/windows/notes.exe
dist/macos/Notes.app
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
targets = ["windows-x64", "macos", "linux-x64", "freebsd-x64"]
```

All installers can be built on the same computer. In `main`, the ending is left out; each system finds its own.
Leave out the systems that you have no program for. What is different on FreeBSD is [explained here](freebsd.md).

## The next version

Change `version` and build again. The new installer recognises the old version, updates it in place, removes
files that no longer exist and keeps the settings of the user. For this to work, never change the `id`.

## Before you publish

```sh
installwerk test out/Acme-Notes-Setup-1.4.0-linux-x64.run --from Acme-Notes-Setup-1.3.0-linux-x64.run
```

tries the finished installer: it installs the program, installs it once more, upgrades it from the older version and
removes it again. Then it says what is left behind, for example because a command has no `undo`, and whether the settings
of the user have survived the upgrade. Without `--from`, there is no upgrade.

On macOS, Linux and FreeBSD, a program for a single user is tried in a personal folder of its own. Windows does not know
such a thing, and a program for everyone or with a background service belongs to the whole computer, so there it
is installed for real. The trial refuses to begin if the program is installed already or if files of it are there. The
best place for it is [continuous integration](recipes.md#building), where every computer is new.

If the installer asks questions, answer them [as usual](command-line.md) at the end, behind two hyphens:

```sh
installwerk test out/Acme-Notes-Setup-1.4.0-linux-x64.run -- --answer port=8080
```

## What people see

- The language of their computer, if the installer knows it, and light or dark as they prefer.
- By default no question for administrator rights: the program is installed for the person who starts the
  installer. This can be changed with `scope`.
- If something goes wrong or somebody cancels, everything is put back as it was before.
- On Linux and FreeBSD, downloads may not be executed at first. People allow it in the properties of the `.run` file or
  with `chmod +x`. [Packages](publishing.md#packages), such as `.deb` and `.rpm`, do not need that.

Windows and macOS warn about programs without a signature. How to sign, and everything else around
publishing, is explained in [Publishing](publishing.md).
