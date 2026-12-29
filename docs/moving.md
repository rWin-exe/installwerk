# Moving from Inno Setup or NSIS

```sh
installwerk import setup.iss
```

reads the script, `.iss` or `.nsi`, and writes `installwerk.toml` next to it. The script stays as it is. Then it tells
which parts of the script need your attention, with their lines. The same list is at the end of the project file.

In the Studio, open the script like a project or drag it into the window. It shows the list, and writes the project file
as soon as you save.

## What is taken over

| In the script | In the project |
|---|---|
| Name, version, publisher, addresses, licence and icon | `[app]` |
| Folder, and who gets the program | `[install]` |
| Files with patterns and exceptions; those that must not be replaced | `[[files]]`, with `keep` |
| Components or sections | `[[components]]` |
| Tasks | `[[options]]`; Installwerk asks those about shortcuts itself, in every language |
| Shortcuts, also those that start together with the computer | `[shortcuts]` |
| Values in the registry for file types and links | `[[file_types]]` and `[[links]]` |
| Search path and variables | `[environment]` |
| All other values in the registry | `[[registry]]` |
| Programs that run, together with their counterpart when uninstalling | `[[commands]]` with `undo` |
| `sc create` | `[[services]]` |
| Installers of .NET, Visual C++ and WebView2 | `requirements.software` |
| Languages and texts in these languages | `design.languages` and texts such as `{ en = "Manual", de = "Handbuch" }` |

Definitions, included files, macros and conditions are followed. Many lines often become one: five values in the registry
are a single file type.

## What is left to you

Code can do anything, so the import does not guess what it is for. These settings do the same in most cases:

| In the script | In the project |
|---|---|
| Checks before anything is installed | `[requirements]` and `[[software]]` |
| Pages with questions | `[[pages]]` |
| Steps after the files are copied | `[[commands]]` |
| Deleting what the program has created | `undo` in `[[commands]]`; the [recipes](recipes.md#integration) show how |

Some conditions can only be checked while installing, for example whether a file exists. Files, shortcuts and values that
depend on them are taken over without the condition, and commands are left out. Both are on the list.

## Values from outside

Many scripts get their version on the command line, for example with `/DVersion=1.2`. The project then reads the environment
variable of the same name while building, which suits continuous integration: `version = "{env:Version}"`. If you
prefer a fixed value, give it to the import:

```sh
installwerk import setup.iss --define Version=1.2 --force
```

`--force` replaces the project file of the last attempt.

## People who already have the program

For Windows, the old installer and the new one are two different programs. Without further ado, both would be in the
list of installed programs. That is why the project file ends with a command that removes the old version first. It is only a
suggestion, because it also deletes files next to the program that the old installer knows, for example settings. Remove the
`#` signs if that is fine, and try it before you publish it.

## What is different afterwards

- Installers need Windows 10 or later with 64 bits. Programs for 32 bits still work, but go to `C:\Program Files` as well.
- The last page offers to start the main program and nothing else.
- When uninstalling, every value in the registry that was written disappears, and nothing that was not installed.

Then `installwerk check` looks for mistakes, `installwerk build` creates the installer, and
[`installwerk test`](guide.md#before-you-publish) finds out on a Windows computer whether it leaves something behind. The
same project also builds installers for the other systems as soon as there are files for them.
