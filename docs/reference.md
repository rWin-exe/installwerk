# Project file reference

*Generated from the source code; changes belong into `crates/builder/src/project.rs`.*

A project is a file called `installwerk.toml`. Only `[app]` with a name and a version and one
`[[files]]` section are required.

## `[app]`

Your program.

| Setting | Meaning | Default |
|---|---|---|
| `id` | Permanent ID such as `com.example.notes`. It connects new versions with installed ones, so never change it after the first release. |  |
| `name` | Name of the program as people see it. | **required** |
| `version` | Version number, for example `1.4.0`. Use `{env:NAME}` to take it from an environment variable. | **required** |
| `publisher` | Person or company that publishes the program. |  |
| `description` | One sentence that says what the program does. |  |
| `website` | Address of the website. |  |
| `support` | Address where people get help. |  |
| `copyright` | Copyright notice, for example `© 2026 Example Ltd`. |  |
| `main` | The program that is started from the menu. Endings such as `.exe` or `.app` are found automatically. The path is relative to the installation folder. |  |
| `icon` | Icon as PNG or ICO file, square, ideally 1024 × 1024 pixels. |  |
| `license` | Text file with licence terms that have to be accepted. One file or one per language: `{ en = "license.en.txt", de = "license.de.txt" }`. |  |

## `[install]`

How and where the program gets installed.

| Setting | Meaning | Default |
|---|---|---|
| `scope` | Who gets the program.<br>`user`: Only for the current user. Needs no administrator rights.<br>`machine`: For everybody who uses the computer. Needs administrator rights.<br>`ask`: Let people decide. | `"user"` |
| `folder` | Installation folder. The default fits the conventions of each system. |  |
| `ask_folder` | Let people choose another folder. | `true` |
| `allow_downgrade` | Allow replacing a newer version with an older one. | `false` |

## `[[files]]`

The files to install.

| Setting | Meaning | Default |
|---|---|---|
| `from` | A folder (its contents are installed), a single file, or a pattern such as `docs/**/*.pdf`. `{os}`, `{arch}` and `{target}` stand for the system being built for. The project file and the folder with the finished installers are left out automatically. | **required** |
| `to` | Folder on the target computer. | `"{app}"` |
| `exclude` | Files to leave out, for example `*.pdb` or `logs/**`. A list: `["*.pdb", "logs/**"]`. A name alone counts in every folder, and `./logs` only at the top. |  |
| `rename` | Installs the file under another name. Possible only when `from` is a single file. |  |
| `keep` | Settings that belong to the user: installed once, never overwritten or removed silently. | `false` |
| `executable` | Mark as program on macOS, Linux and FreeBSD. Usually detected automatically. |  |
| `fill` | Replace placeholders such as `{app}` or `{answer:port}` inside of the file, for example in a configuration file. | `false` |
| `only` | The systems this is meant for. For example `"windows"` or `["macos", "linux-x64"]`. Default: all. |  |
| `component` | Only if this component is selected. |  |
| `option` | Only if this option is ticked. |  |

## `[[components]]`

Parts of the program that people can leave out.

| Setting | Meaning | Default |
|---|---|---|
| `id` | Short name for the project file, for example `docs`. | **required** |
| `name` | Name shown in the installer. | **required** |
| `description` | One text for everybody or one per language: `{ en = "Notes", de = "Notizen" }`. |  |
| `required` | Always installed; people see it but cannot remove it. | `false` |
| `selected` | Whether it is ticked at the beginning. | `true` |

## `[[options]]`

Additional yes/no questions.

| Setting | Meaning | Default |
|---|---|---|
| `id` | Short name for the project file, for example `examples`. | **required** |
| `label` | The text next to the checkbox. | **required** |
| `selected` | Whether it is ticked at the beginning. | `false` |

## `[shortcuts]`

Where the main program can be started from.

| Setting | Meaning | Default |
|---|---|---|
| `menu` | Entry in the start menu or application list. | `true` |
| `desktop` | Icon on the desktop. | `"optional"` |
| `autostart` | Start together with the computer. | `false` |

### `[[shortcuts.extra]]`

Further shortcuts, for example to a manual or a second program.

| Setting | Meaning | Default |
|---|---|---|
| `name` | The text under the icon. | **required** |
| `target` | The file to open, relative to the installation folder. | **required** |
| `args` | Arguments passed to the program. |  |
| `menu` | Entry in the start menu or application list. | `true` |
| `desktop` | Icon on the desktop. | `false` |
| `autostart` | Start together with the computer. | `false` |
| `only` | The systems this is meant for. For example `"windows"` or `["macos", "linux-x64"]`. Default: all. |  |
| `component` | Only if this component is selected. |  |
| `option` | Only if this option is ticked. |  |

## `[[file_types]]`

Files that are opened with your program. On macOS they are written into the Info.plist of the application bundle.

| Setting | Meaning | Default |
|---|---|---|
| `extension` | Ending without the dot, for example `note`. | **required** |
| `name` | Description, for example `Acme note`. | **required** |
| `open_with` | The program that opens the files. Defaults to the main program. |  |
| `mime` | Technical name of the type, for example `application/x-acme-note`. Only needed if there is an official one. |  |
| `only` | The systems this is meant for. For example `"windows"` or `["macos", "linux-x64"]`. Default: all. |  |
| `component` | Only if this component is selected. |  |
| `option` | Only if this option is ticked. |  |

## `[[links]]`

Links that open your program, for example `acme-notes://…`. On macOS they are written into the Info.plist of the application bundle.

| Setting | Meaning | Default |
|---|---|---|
| `scheme` | The part before the colon, for example `acme-notes`. | **required** |
| `open_with` | The program that opens the links. Defaults to the main program. |  |
| `only` | The systems this is meant for. For example `"windows"` or `["macos", "linux-x64"]`. Default: all. |  |
| `component` | Only if this component is selected. |  |
| `option` | Only if this option is ticked. |  |

## `[environment]`

Terminal commands and environment variables.

| Setting | Meaning | Default |
|---|---|---|
| `commands` | Programs that people can start in the terminal by their name. For example `["notes"]`. |  |
| `variables` | Variables of the system that other programs can read. For example `{ ACME_HOME = "{app}" }`. |  |

## `[[registry]]`

Values in the Windows registry. Your program only needs this for things that others look up there.

| Setting | Meaning | Default |
|---|---|---|
| `key` | The key, for example `Software\Acme\Notes`. It belongs to the user or to the computer, depending on who the program is installed for. Start with `HKCU\` or `HKLM\` to decide yourself. Inside of quotes, every backslash has to be written twice. | **required** |
| `name` | Name of the value. Without a name, it is the default value of the key. |  |
| `value` | A text, a number or a list of texts. | **required** |
| `component` | Only if this component is selected. |  |
| `option` | Only if this option is ticked. |  |

## `[[services]]`

Programs that run in the background, even if nobody is logged in.

| Setting | Meaning | Default |
|---|---|---|
| `name` | Technical name without spaces, for example `acme-sync`. | **required** |
| `label` | Name shown to people. Defaults to the technical name. |  |
| `description` | One sentence that says what it does. |  |
| `program` | The program, relative to the installation folder. | **required** |
| `args` | Arguments passed to the program. |  |
| `start` | When it starts.<br>`automatic`: Right after the installation and then together with the computer.<br>`manual`: Only when somebody starts it. | `"automatic"` |
| `only` | The systems this is meant for. For example `"windows"` or `["macos", "linux-x64"]`. Default: all. |  |
| `component` | Only if this component is selected. |  |
| `option` | Only if this option is ticked. |  |

## `[[commands]]`

Programs that run as part of the installation, for everything that has no section of its own.

| Setting | Meaning | Default |
|---|---|---|
| `run` | One of your programs, or a program of the system such as `systemctl`. | **required** |
| `args` | Arguments passed to the program. |  |
| `on` | When the command runs.<br>`both`: For a new installation, an upgrade and a repair.<br>`install`: Only for a new installation. A component or an option that is chosen later is new as well.<br>`upgrade`: Only when another version replaces the installed one, not for a repair. | `"both"` |
| `moment` | Before or after the files are copied.<br>`before`: Before anything is copied. Only programs of the system can be used then.<br>`after`: When all files are in place. | `"after"` |
| `optional` | Continue even if the command fails. Otherwise a failure undoes the installation. | `false` |
| `undo` | Takes the effect back when uninstalling, or when the component is deselected later. For example `{ run = "notes", args = ["--cleanup"] }`. |  |
| `undo.run` | One of your programs, or a program of the system. | **required** |
| `undo.args` | Arguments passed to the program. `{delete_settings}` becomes `true` or `false`, depending on whether people want to get rid of their settings as well. |  |
| `only` | The systems this is meant for. For example `"windows"` or `["macos", "linux-x64"]`. Default: all. |  |
| `component` | Only if this component is selected. |  |
| `option` | Only if this option is ticked. |  |

## `[requirements]`

What the computer has to offer.

| Setting | Meaning | Default |
|---|---|---|
| `windows` | Oldest version of Windows that works. For example `"10"`, `"11 24H2"` or a build number such as `"19045"`. |  |
| `macos` | Oldest version of macOS that works, for example `13`. Usually taken from your application. |  |
| `glibc` | Oldest Linux that works, measured by its C library, for example `2.35`. Usually taken from your program. |  |
| `freebsd` | Oldest version of FreeBSD that works, for example `14.3`. Usually taken from your program. |  |
| `memory` | Memory in gigabytes. People with less are warned but can go on. |  |
| `software` | Common software that your program needs on Windows. If it is missing, it is loaded from its publisher. For example `["vcredist", "dotnet-desktop-10"]`. Known are `vcredist`, `webview2` and, with any version at the end, `dotnet-10`, `dotnet-desktop-10` and `aspnetcore-10`. |  |
| `deb` | Packages that Debian and Ubuntu have to install as well, for example `ffmpeg`. Only for `deb`. The common libraries that your programs use are found automatically. |  |
| `rpm` | Packages that Fedora, openSUSE and Red Hat have to install as well, for example `ffmpeg`. Only for `rpm`. The libraries that your programs use are found automatically. |  |
| `pacman` | Packages that Arch Linux has to install as well, for example `ffmpeg`. Only for `pacman`. The common libraries that your programs use are found automatically. |  |
| `xbps` | Packages that Void Linux has to install as well, for example `ffmpeg`. Only for `xbps`. The common libraries that your programs use are found automatically. |  |
| `eopkg` | Packages that Solus has to install as well, for example `ffmpeg`. Only for `eopkg`. The common libraries that your programs use are found automatically. |  |
| `pisi` | Packages that PisiLinux has to install as well, for example `ffmpeg`. Only for `pisi`. The common libraries that your programs use are found automatically. |  |
| `gpkg` | Packages that Gentoo has to install as well, for example `media-video/ffmpeg`. Only for `gpkg`. The common libraries that your programs use are found automatically. |  |
| `slackware` | Packages that have to be there on Slackware as well, for example `ffmpeg`. Only for `slackware`, which installs nothing by itself. The package names those that are missing, and also the libraries that your programs use. |  |
| `apk` | Packages that Alpine Linux has to install as well, for example `ffmpeg`. Only for `apk`. The libraries that your programs use are found automatically. |  |
| `pkg` | Packages that FreeBSD has to install as well, for example `ffmpeg`. Only for `pkg`. The libraries that your programs use are found automatically. |  |

## `[[software]]`

Software of others that your program needs. If it is missing, its own installer runs first.

| Setting | Meaning | Default |
|---|---|---|
| `name` | Name of the software as people know it. | **required** |
| `found` | How to recognise that it is installed already. For example `{ path = "C:/Acme/driver.dll" }`, `{ command = "acme" }` or `{ registry = "HKLM\\Software\\Acme\\Version", version = "2.1" }`. | **required** |
| `found.path` | A file or folder. A star at the end stands for anything, for example `{programs}/Acme/2.*`. |  |
| `found.command` | A program that can be started by its name. |  |
| `found.registry` | A value in the Windows registry: the key and, after the last backslash, the name of the value. |  |
| `found.version` | Oldest version that works. The registry value has to contain a version then. |  |
| `from` | Its installer as a file of your project. It becomes a part of your installer. |  |
| `url` | The address of its installer, if it is not a part of yours. It is only loaded when it is needed. |  |
| `sha256` | Checksum (SHA-256) of the loaded file, so that nobody can replace it. |  |
| `args` | Arguments that make it install without questions, for example `/quiet`. A list: `["/quiet", "/norestart"]`. |  |
| `only` | The systems this is meant for. For example `"windows"` or `["macos", "linux-x64"]`. Default: all. |  |
| `component` | Only if this component is selected. |  |
| `option` | Only if this option is ticked. |  |

## `[[pages]]`

Pages with questions of your own. The answers can be used in files, arguments and values.

| Setting | Meaning | Default |
|---|---|---|
| `title` | Heading of the page. | **required** |
| `text` | Explanation below the heading. |  |
| `fields` | The questions on this page. |  |
| `fields.id` | Short name, for example `port`. Use the answer as `{answer:port}`. | **required** |
| `fields.label` | The question or the name of the field. | **required** |
| `fields.help` | Explanation below the field. |  |
| `fields.type` | What can be entered.<br>`text`: Any text.<br>`number`: A whole number.<br>`password`: Hidden while typing and never stored anywhere.<br>`choice`: One of several alternatives.<br>`folder`: A folder on the computer.<br>`file`: A file that exists on the computer.<br>`checkbox`: Yes or no; the answer is `true` or `false`. | `"text"` |
| `fields.default` | The suggested answer. |  |
| `fields.required` | Nobody can go on without an answer. | `false` |
| `fields.min` | Smallest number or, for texts, the least number of letters. |  |
| `fields.max` | Largest number or, for texts, the greatest number of letters. |  |
| `fields.choices` | The alternatives if the type is `choice`. For example `["small", "large"]` or `[{ value = "s", label = "Small" }]`. |  |
| `only` | The systems this is meant for. For example `"windows"` or `["macos", "linux-x64"]`. Default: all. |  |
| `component` | Only if this component is selected. |  |
| `option` | Only if this option is ticked. |  |

## `[design]`

Look and languages of the installer.

| Setting | Meaning | Default |
|---|---|---|
| `theme` | Whether the installer appears light or dark.<br>`auto`: Follows the setting of the computer.<br>`light`: Always light.<br>`dark`: Always dark. | `"auto"` |
| `style` | How people get through the installation.<br>`guided`: Leads through several pages and explains every step.<br>`express`: A single click is enough. Whoever wants to know more can open the details. | `"guided"` |
| `accent` | Colour of buttons and highlights, for example `#2f6fed`. It becomes a little darker or lighter where writing could not be read otherwise. |  |
| `banner` | PNG image shown at the side of the first page. |  |
| `background` | PNG image behind the icons of a disk image for macOS, best with 1280 x 800 pixels. Only for `dmg`. Without one, an arrow in your colour shows where to drag the application. |  |
| `languages` | Languages that people can choose from. The one of their computer is suggested. For example `["en", "de"]`. Default: all that Installwerk knows. |  |

## `[build]`

What to build.

| Setting | Meaning | Default |
|---|---|---|
| `output` | Folder for the finished installers. | `"out"` |
| `name` | File name without ending. Packages get the name that their package manager expects instead. | `"{name}-Setup-{version}-{target}"` |
| `formats` | What to build for each system. For example `["installer", "portable", "deb"]`. Default: `["installer"]`.<br>`installer`: The installer with its wizard.<br>`portable`: An archive that only has to be unpacked. Nothing gets installed.<br>`dmg`: A disk image for macOS. An application is dragged into the folder of all applications; if there is more to set up, the image contains the installer.<br>`msi`: An MSI package, with which companies distribute programs to many computers. It is installed for everyone and asks nothing.<br>`deb`: A package for Debian, Ubuntu and their relatives.<br>`rpm`: A package for Fedora, openSUSE, Red Hat and their relatives.<br>`pacman`: A package for Arch Linux, Manjaro and their relatives.<br>`xbps`: A package for Void Linux.<br>`eopkg`: A package for Solus, which only exists for Intel and AMD processors.<br>`pisi`: A package for PisiLinux, which only exists for Intel and AMD processors.<br>`gpkg`: A package for Gentoo, which its users install without compiling anything.<br>`slackware`: A package for Slackware and its relatives.<br>`apk`: A package for Alpine Linux. Its C library differs from that of the others, so it needs programs that were built for it.<br>`pkg`: A package for FreeBSD. |  |
| `targets` | Systems to build for. Without a choice, it is the system you are using. For example `["windows-x64", "macos", "linux-x64"]`. |  |
| `compression` | How thoroughly the files are compressed.<br>`small`: Small files for publishing. Takes a little longer.<br>`fast`: Larger files, but finished sooner. Good for trying things out. | `"small"` |

## `[publish]`

How the finished files get to people.

| Setting | Meaning | Default |
|---|---|---|
| `url` | Address of the folder on the web into which you upload the finished files. For example `https://acme.example/downloads`. `{version}` is replaced, which suits download pages with a folder for each version. |  |
| `managers` | Package managers that get a description of your program. It only has to be handed in there. For example `["winget", "homebrew"]`. The files are in folders of the same name next to the installers.<br>`winget`: Comes with Windows. Needs the installer.<br>`homebrew`: The usual one on macOS. Needs a disk image, a portable archive or the installer.<br>`scoop`: For Windows, without administrator rights. Needs the portable archive. |  |
| `updates` | Whether installed programs can update themselves. `"off"`, `"manual"` or `"daily"`. A file ending in `.update.json` is written next to the installers; upload it together with them.<br>`off`: New versions have to be installed by hand.<br>`manual`: Your program or the people themselves start the search.<br>`daily`: Once a day after logging in. People are only bothered if there is something new, and can switch it off. | `"off"` |
| `news` | Text file that tells what is new. People see it before they update. One file or one per language: `{ en = "news.en.txt", de = "news.de.txt" }`. |  |
| `feed` | Address of the file that tells about updates. Usually it is in the folder with the downloads. Only needed if the address for downloads contains `{version}`. It is found automatically for download pages of GitHub. |  |
| `key` | Public half of the key that protects updates. The other half stays on your computer. The command `installwerk key` creates it. |  |

## `[signing]`

Programs that sign the finished files. Without a signature, the systems warn about unknown software.

| Setting | Meaning | Default |
|---|---|---|
| `windows` | Command that signs programs for Windows. The installer and the uninstaller get a signature. For example `signtool sign /a /fd sha256 /tr http://timestamp.digicert.com /td sha256 "{file}"`. |  |
| `macos` | Command that signs applications and disk images for macOS. For example `codesign --force --options runtime --timestamp --sign "Developer ID" "{file}"`. |  |
| `linux` | Command that signs the files for Linux. For example `gpg --batch --detach-sign "{file}"`. |  |
| `freebsd` | Command that signs the files for FreeBSD. For example `gpg --batch --detach-sign "{file}"`. |  |

## `[texts]`

Replaces texts of the installer. Per language: `[texts.en]`. The command `installwerk texts` lists all of them.

## Folders

Paths on the target computer start with one of these:

| Placeholder | Stands for |
|---|---|
| `{app}` | installation folder |
| `{programs}` | folder that contains all programs |
| `{home}` | personal folder of the user |
| `{desktop}` | desktop |
| `{documents}` | documents of the user |
| `{config}` | settings of programs |
| `{data}` | data of programs |
| `{bin}` | folder for commands |
| `{temp}` | temporary files |

`{name}`, `{version}`, `{publisher}`, `{id}`, `{os}`, `{arch}`, `{target}` and `{env:NAME}` are filled in
while building. Write `{{` and `}}` for plain braces.
