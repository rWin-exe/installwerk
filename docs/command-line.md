# Command line of finished installers

Every installer that Installwerk builds understands these options. They make it possible to install a
program on many computers or from a script, without any window. For MSI packages, there are
[commands of Windows](msi.md#for-administrators) instead.

```sh
setup --silent --folder "/opt/notes" --components "+docs,-examples"
```

| Option | Effect |
|---|---|
| `--silent` | Install without window and without questions. `/S` means the same. |
| `--text` | Ask in the terminal instead of opening a window |
| `--yes` | With `--text`: take all suggestions |
| `--scope user\|machine` | Install just for the current user or for everyone |
| `--folder PATH` | Installation folder |
| `--components LIST` | `a,b` selects exactly these components, `+a,-b` changes the suggestion |
| `--options LIST` | Options, same notation |
| `--language CODE` | Language, for example `en` or `de` |
| `--answer ID=VALUE` | Answer to a question of the program; can be repeated |
| `--answers FILE` | Take all answers from a file |
| `--save-answers FILE` | Write all answers except for passwords into a file |
| `--log PATH` | Write the log to this file |
| `--dry-run` | Show what would be done without changing anything; also together with `--uninstall` |
| `--list` | List the contents |
| `--verify` | Check whether the file is complete and undamaged |
| `--extract PATH` | Unpack the files without installing them |
| `--uninstall` | Remove the installed program |
| `--delete-settings` | With `--uninstall`: also delete settings |
| `--licenses` | Show the licences of the software in this installer |
| `--version`, `--help` | Show version or help |

Two different orders at once, for example `--list --uninstall`, are a mistake (exit code 2).

Without `--silent` and `--text`, the installer opens a window. If that is not possible on Linux or FreeBSD, for example
because a library is missing, it asks in the terminal instead. Started on the desktop, it opens one itself.

## Updates

If the project offers updates, the uninstaller that stays on the computer also understands:

| Option | Effect |
|---|---|
| `--update` | Install the latest version; with `--silent` without a window |
| `--check-update` | Tell whether there is a newer version |
| `--offer-update` | Look quietly, at most once a day, and open a window if there is something new |

[Publishing](publishing.md#updates) explains how a program uses them.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Success |
| 1 | Failed; all changes were undone |
| 2 | Wrong command line |
| 3 | Cancelled |
| 4 | Administrator rights are needed |
| 5 | Not possible on this computer: it is too old, there is not enough space, or a newer version is installed |
| 6 | The file is damaged or incomplete |
| 7 | The program is still open and did not close when asked to |
| 10 | Success, but the computer has to be restarted |
| 11 | Only for `--check-update`: there is a newer version |

## Files with answers

`--save-answers` writes down everything that was decided, either in the window or on the command line. With
`--dry-run` nothing gets installed, which is the easiest way to get a template:

```sh
setup --dry-run --save-answers answers.json
setup --silent --answers answers.json --answer password=…
```

```json
{
  "scope": "user",
  "folder": "",
  "components": ["program", "manual"],
  "options": ["shortcut-desktop"],
  "language": "en",
  "answers": { "port": "8080" }
}
```

Everything can be left out; the suggestion applies then. Options on the command line have priority.

## Administrator rights

Installing for everyone needs administrator rights. The window and the text mode ask for them when they are
needed. With `--silent` nobody can be asked, so start the installer with these rights in the first place,
for example with `sudo`.

## Log

A log is always written. After a failure its path is shown; by default it is in the folder for temporary
files and called `<id>-setup.log`. On macOS, Linux and FreeBSD, only the person who started the installer can
read it there.

## Upgrading and uninstalling

Running a newer installer upgrades the installed version in place and reuses earlier decisions, so
`--silent` alone is enough. The uninstaller accepts `--silent` and `--delete-settings` as well, and `--dry-run`
shows what it would delete. It does not know the contents of the installer, so it refuses `--list`, `--verify`,
`--extract` and `--licenses`.
