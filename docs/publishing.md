# Publishing

How the finished files get to people: which forms there are, how to sign them, how package managers learn
about them, and how installed programs update themselves. Everything can also be set in the Studio, in the
area *Build*.

## What to build

```toml
[build]
targets = ["windows-x64", "macos", "linux-x64"]
formats = ["installer", "portable", "dmg", "deb", "rpm"]
```

| Form | For | What it is |
|---|---|---|
| `installer` | all | The installer with its wizard: `.exe`, `.zip` with an application for macOS, `.run` |
| `portable` | all | An archive that only has to be unpacked |
| `dmg` | macOS | A disk image. An application is dragged into the folder of all applications; if there is more to set up, the image contains the installer |
| `deb` | Linux | A package for Debian, Ubuntu and their relatives |
| `rpm` | Linux | A package for Fedora, openSUSE, Red Hat and their relatives |

Every form can be built on every system. In packages, nobody can be asked anything, so your suggestions
apply. The libraries that your programs need are found automatically; name further packages in
`[requirements]`:

```toml
[requirements]
deb = ["ffmpeg"]
rpm = ["ffmpeg >= 6"]
```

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
for example in a small file next to your program:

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
