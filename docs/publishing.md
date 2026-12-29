# Publishing

How the finished files get to people: which forms there are, how to sign them, how package managers learn
about them, and how installed programs update themselves. Everything can also be set in the Studio, in the
area *Build*.

## What to build

```toml
[build]
targets = ["windows-x64", "macos", "linux-x64", "freebsd-x64"]
formats = ["installer", "portable", "dmg", "deb", "rpm", "pacman", "pkg"]
```

| Form | For | What it is |
|---|---|---|
| `installer` | all | The installer with its wizard: `.exe`, `.zip` with an application for macOS, `.run` |
| `portable` | all | An archive that only has to be unpacked |
| `dmg` | macOS | A disk image. An application is dragged into the folder of all applications; if there is more to set up, the image contains the installer |
| `msi` | Windows | A package with which companies distribute programs to many computers, see [MSI packages](msi.md) |
| `deb`, `rpm`, `pacman`, `xbps`, `eopkg`, `pisi`, `gpkg`, `slackware`, `apk` | Linux | Packages for the package managers of the distributions, see below |
| `pkg` | FreeBSD | A package for the package manager of [FreeBSD](freebsd.md) |

Every form can be built on every system. Forms that a system does not have are left out for it.

### Packages

A package lets the package manager of the system install, upgrade and remove your program. Nobody can be asked anything
then, so your suggestions apply: the selected components, the ticked options and the default answers. The same goes for
[MSI packages](msi.md) on Windows, which have a page of their own.

| Form | Package for | How people install it |
|---|---|---|
| `deb` | Debian, Ubuntu, Linux Mint | `sudo apt install ./FILE` |
| `rpm` | Fedora, Red Hat | `sudo dnf install ./FILE` |
| | openSUSE | `sudo zypper install --allow-unsigned-rpm ./FILE` |
| `pacman` | Arch Linux, Manjaro | `sudo pacman -U FILE` |
| `xbps` | Void Linux | `xbps-rindex -a FILE`, then `sudo xbps-install -R . NAME` |
| `eopkg` | Solus | `sudo eopkg install FILE` |
| `pisi` | PisiLinux | `sudo pisi install FILE` |
| `gpkg` | Gentoo | [three commands](#gentoo) |
| `slackware` | Slackware | as `root`: `upgradepkg --install-new FILE` |
| `apk` | Alpine Linux | `sudo apk add --allow-untrusted ./FILE` |
| `pkg` | FreeBSD | as `root`: `pkg install ./FILE` |

Void Linux only installs from collections of packages; its first command turns the folder with the file into one.

**Libraries.** The packages that contain the libraries of your programs are found automatically. For Debian, Arch
Linux, Void Linux, Solus, PisiLinux and Gentoo, Installwerk has to know the name of each package. `installwerk check`
tells if one is missing. Name it in the project then, together with everything else that your program needs:

```toml
[requirements]
deb = ["ffmpeg"]
rpm = ["ffmpeg >= 6"]
pacman = ["ffmpeg"]
```

Fedora and openSUSE get the same file, but some packages have different names there. Such a choice is written in
brackets: `rpm = ["(python3-pillow or python3-Pillow)"]`. For Debian, it is `deb = ["pkexec | policykit-1"]`.

**Versions.** `2.0.0-beta.1` is older than `2.0.0` for every package manager. Some of them do not allow such a name, so
it is written differently in their packages, for example `2.0.0_beta1`.

**Commands.** `on = "install"` and `on = "upgrade"` work in packages as well. The package managers of Fedora, openSUSE
and FreeBSD do not tell whether the same version is installed once more, so that counts as an upgrade there. PisiLinux
and Slackware only run commands when the files are there: `moment = "before"` is not possible, and for `undo` your own
program is already gone.

**Alpine Linux** has another C library than all other distributions. Programs that were built elsewhere do not start
there, and neither does the installer. Whether that concerns you depends on your program:

- A single file without any libraries runs everywhere. Go creates one with `CGO_ENABLED=0`, Rust with the target
  `x86_64-unknown-linux-musl`. Just add `apk` to the forms.
- Everything else has to be built on Alpine Linux as well. These programs get a folder of their own, and the packages
  a second step:

  ```toml
  [[files]]
  from = "dist/{env:SYSTEM}"
  ```

  ```sh
  SYSTEM=linux installwerk build --target linux-x64 --format installer --format deb --format rpm
  SYSTEM=alpine installwerk build --target linux-x64 --format apk
  ```

**Solus** and **PisiLinux** only exist for Intel and AMD processors. Packages for Solus cannot run any `[[commands]]`.
For the same reason, services start and end together with the computer there, not right after installing or removing
the package.

**Slackware** installs exactly what people tell it, and nothing else. So the package looks for everything that your
program needs, and names what is missing.

#### Gentoo

Gentoo only installs packages from one folder. `NAME` is the name at the beginning of the file:

```sh
sudo install -Dt /var/cache/binpkgs/app-misc/NAME FILE
sudo emaint binhost --fix
sudo emerge --usepkg app-misc/NAME
```

It also insists on how the file is called, and there is no place for the processor: the name ends with `-1` for Intel
and AMD processors, and with `-2` for ARM. When people update their system, Gentoo mentions that it has no recipe for
your package. That is only a hint.

## Signatures

Windows and macOS warn about programs that nobody has signed. Installwerk calls the program for signing that
you already use, for every file that needs it. `{file}` stands for the file, `{env:NAME}` for a variable, so
that passwords never get into the project.

```toml
[signing]
windows = 'signtool sign /a /fd sha256 /tr http://timestamp.digicert.com /td sha256 "{file}"'
macos = './sign.sh "{file}"'
linux = 'gpg --batch --yes --detach-sign "{file}"'
```

On Windows, the uninstaller gets a signature of its own. `installwerk build --unsigned` leaves all signatures
out, for example to try something out.

Several steps go into a script of your own. For macOS, that is usually signing and having the file checked by
Apple:

```sh
#!/bin/sh
set -e
codesign --force --options runtime --timestamp --sign "Developer ID Application: Acme" "$1"
case "$1" in
  *.app) ditto -c -k --keepParent "$1" "$1.zip"; upload="$1.zip" ;;
  *) upload="$1" ;;
esac
xcrun notarytool submit "$upload" --keychain-profile acme --wait
xcrun stapler staple "$1"
rm -f "$1.zip"
```

There are free programs that sign for Windows and macOS on other systems as well; they fit into the same
place.

## Package managers

```toml
[publish]
url = "https://acme.example/downloads"
managers = ["winget", "homebrew", "scoop"]
```

`url` is the folder into which you upload the finished files. For each package manager, a description is
written into a folder of the same name next to them. It contains the addresses and checksums; it only has to
be handed in at the collection of the package manager.

A folder for each version is possible as well: `https://acme.example/downloads/{version}`.

## Updates

Installed programs can look for new versions, load them and install them. All that is needed is web space for
ordinary files.

1. **Switch it on.**

   ```toml
   [publish]
   url = "https://acme.example/downloads"
   updates = "daily"
   news = "news.txt"
   ```

   With `daily`, the search runs once a day after logging in. People are only bothered if there is something
   new, and they can switch it off while installing. With `manual`, only your program or the people themselves
   start it.

2. **Create a key.** `installwerk key` does that once for each project. The public half gets into the project,
   the secret half stays on your computer.

3. **Keep a copy of the key** in a safe place: `installwerk key --export "notes key.txt"`. Without the secret
   half, installed programs cannot be updated any more. On another computer, `installwerk key --import` takes
   it over; for automatic builds, put its contents into the variable `INSTALLWERK_KEY`.

4. **Build and upload.** Next to the installers there is a file that ends in `.update.json`. Upload it
   together with them, best as the last one.

The file is signed, and it contains the checksum of every installer. So nobody else can publish an update,
not even somebody who has taken over the web server.

### Download pages of GitHub

The address of a release contains its version, while installed programs need an address that stays. For
GitHub, Installwerk knows it:

```toml
url = "https://github.com/acme/notes/releases/download/v{version}"
```

Attach the file ending in `.update.json` to the release like all others. Elsewhere, name the address with
`feed`.

### Asking from your own program

The uninstaller takes care of updates, because it is always there. Its place is available as `{updater}`,
for example in a small file next to your program. Packages have no such program, because the system or the company
updates them. There, `{updater}` stays in the file as it is:

```toml
[[files]]
from = "updater.txt"    # contains only {updater}
fill = true
```

| Call | What happens |
|---|---|
| `--offer-update` | Looks quietly, at most once a day, and opens a window if there is something new |
| `--update` | Opens the window for updates, for a menu entry such as *Look for updates* |
| `--check-update` | Exit code 11 and one line such as `{"version":"2.0","news":"…"}` if there is something new, otherwise 0 |
| `--update --silent` | Updates without any window |

```python
# Python
updater = pathlib.Path(__file__).with_name("updater.txt").read_text().strip()
subprocess.Popen([updater, "--offer-update"])
```

```csharp
// C#
var updater = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "updater.txt")).Trim();
Process.Start(updater, "--offer-update");
```

Packages for package managers have no updater, because the package manager does its work. Archives have none
either, as nothing was installed.
