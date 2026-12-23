# Command line of finished installers

Every installer that Installwerk builds understands these options. They make it possible to install a
program on many computers or from a script, without any window.

```sh
setup --silent --folder "/opt/notes" --components "+docs,-examples"
```

| Option | Effect |
|---|---|
| `--silent` | Install without window and without questions. `/S` means the same. |
| `--text` | Ask in the terminal instead of opening a window |
| `--scope user\|machine` | Install just for the current user or for everyone |
| `--folder PATH` | Installation folder |
| `--components LIST` | `a,b` selects exactly these components, `+a,-b` changes the suggestion |
| `--options LIST` | Options, same notation |
| `--language CODE` | Language, for example `en` or `de` |
| `--log PATH` | Write the log to this file |
| `--dry-run` | Show what would be done without changing anything |
| `--list` | List the contents |
| `--verify` | Check whether the file is complete and undamaged |
| `--extract PATH` | Unpack the files without installing them |
| `--uninstall` | Remove the installed program |
| `--delete-settings` | With `--uninstall`: also delete settings |
| `--version`, `--help` | Show version or help |

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Success |
| 1 | Failed; all changes were undone |
| 2 | Wrong command line |
| 3 | Cancelled |
| 4 | Administrator rights are needed |
| 5 | Not possible on this computer: newer version installed or not enough space |
| 6 | The file is damaged or incomplete |
| 10 | Success, but the computer has to be restarted |

## Log

A log is always written. After a failure its path is shown; by default it is in the folder for temporary
files and called `<id>-setup.log`.

## Upgrading and uninstalling

Running a newer installer upgrades the installed version in place and reuses earlier decisions, so
`--silent` alone is enough. The uninstaller accepts `--silent` and `--delete-settings` as well.
