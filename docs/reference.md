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
| `main` | The program that is started from the menu, relative to the installation folder. Endings such as `.exe` or `.app` are found automatically. |  |
| `icon` | Icon as PNG file, square, ideally 1024 × 1024 pixels. |  |
| `license` | Text file with licence terms that have to be accepted. One file or one per language. |  |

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
| `from` | A folder (its contents are installed), a single file, or a pattern such as `docs/**/*.pdf`. `{os}`, `{arch}` and `{target}` stand for the system being built for. | **required** |
| `to` | Folder on the target computer. | `"{app}"` |
| `exclude` | Files to leave out, for example `["*.pdb", "logs/**"]`. |  |
| `rename` | New name; possible only when `from` is a single file. |  |
| `keep` | Settings that belong to the user: installed once, never overwritten or removed silently. | `false` |
| `executable` | Mark as program on macOS and Linux. Usually detected automatically. |  |
| `only` | Only on these systems, for example `"windows"` or `["macos", "linux-x64"]`. |  |
| `component` | Only if this component is selected. |  |
| `option` | Only if this option is ticked. |  |

## `[[components]]`

Parts of the program that people can leave out.

| Setting | Meaning | Default |
|---|---|---|
| `id` | Short name used elsewhere in this file, for example `docs`. | **required** |
| `name` | Name shown in the installer. | **required** |
| `description` | One text for everybody or one per language: `{ en = "Notes", de = "Notizen" }`. |  |
| `required` | Always installed; people see it but cannot remove it. | `false` |
| `selected` | Whether it is ticked at the beginning. | `true` |

## `[[options]]`

Additional yes/no questions.

| Setting | Meaning | Default |
|---|---|---|
| `id` | Short name used elsewhere in this file, for example `examples`. | **required** |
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
| `only` | Only on these systems, for example `"windows"` or `["macos", "linux-x64"]`. |  |
| `component` | Only if this component is selected. |  |
| `option` | Only if this option is ticked. |  |

## `[[file_types]]`

Files that are opened with your program.

| Setting | Meaning | Default |
|---|---|---|
| `extension` | Ending without the dot, for example `note`. | **required** |
| `name` | Description, for example `Acme note`. | **required** |
| `open_with` | The program that opens the files. Defaults to the main program. |  |
| `mime` | Technical name of the type, for example `application/x-acme-note`. Only needed if there is an official one. |  |
| `only` | Only on these systems, for example `"windows"` or `["macos", "linux-x64"]`. |  |
| `component` | Only if this component is selected. |  |
| `option` | Only if this option is ticked. |  |

## `[[links]]`

Links that open your program, for example `acme-notes://…`.

| Setting | Meaning | Default |
|---|---|---|
| `scheme` | The part before the colon, for example `acme-notes`. | **required** |
| `open_with` | The program that opens the links. Defaults to the main program. |  |
| `only` | Only on these systems, for example `"windows"` or `["macos", "linux-x64"]`. |  |
| `component` | Only if this component is selected. |  |
| `option` | Only if this option is ticked. |  |

## `[environment]`

Terminal commands and environment variables.

| Setting | Meaning | Default |
|---|---|---|
| `commands` | Programs that people can start in the terminal by their name, for example `["notes"]`. |  |
| `variables` | Variables with their values, for example `{ ACME_HOME = "{app}" }`. |  |

## `[[registry]]`

Values in the Windows registry. Your program only needs this for things that others look up there.

| Setting | Meaning | Default |
|---|---|---|
| `key` | The key, for example `Software\\Acme\\Notes`. It belongs to the user or to the computer, depending on who the program is installed for. Start with `HKCU\\` or `HKLM\\` to decide yourself. | **required** |
| `name` | Name of the value; leave it out for the default value. |  |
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
| `only` | Only on these systems, for example `"windows"` or `["macos", "linux-x64"]`. |  |
| `component` | Only if this component is selected. |  |
| `option` | Only if this option is ticked. |  |

## `[[commands]]`

Programs that run as part of the installation, for everything that has no section of its own.

| Setting | Meaning | Default |
|---|---|---|
| `run` | One of your programs, or a program of the system such as `systemctl`. | **required** |
| `args` | Arguments passed to the program. |  |
| `moment` | Before or after the files are copied.<br>`before`: Before anything is copied. Only programs of the system can be used then.<br>`after`: When all files are in place. | `"after"` |
| `optional` | Continue even if the command fails. Otherwise a failure undoes the installation. | `false` |
| `undo` | Takes the effect back when uninstalling: `{ run = "notes", args = ["--cleanup"] }`. |  |
| `only` | Only on these systems, for example `"windows"` or `["macos", "linux-x64"]`. |  |
| `component` | Only if this component is selected. |  |
| `option` | Only if this option is ticked. |  |

## `[design]`

Look and languages of the installer.

| Setting | Meaning | Default |
|---|---|---|
| `theme` | Light or dark; `auto` follows the setting of the computer. | `"auto"` |
| `style` | `guided` leads through several pages, `express` needs a single click. | `"guided"` |
| `accent` | Colour of buttons and highlights, for example `#2f6fed`. |  |
| `banner` | PNG image shown at the side of the first page. |  |
| `languages` | Languages offered, for example `["en", "de"]`. Default: all that Installwerk knows. |  |

## `[build]`

What to build.

| Setting | Meaning | Default |
|---|---|---|
| `output` | Folder for the finished installers. | `"out"` |
| `name` | File name without ending. | `"{name}-Setup-{version}-{target}"` |
| `targets` | Systems to build for, for example `["windows-x64", "macos", "linux-x64"]`. Default: the system you are using. |  |
| `compression` | `small` for publishing, `fast` for trying things out. | `"small"` |

## `[texts]`

Replaces texts of the wizard, per language: `[texts.en]`.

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
