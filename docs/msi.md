# MSI packages for companies

Companies distribute programs to many computers at once. Their tools expect a package for Windows Installer: group
policies need one, and for others, such as Intune, it is the easiest way. Add the form `msi`:

```toml
[build]
targets = ["windows-x64", "windows-arm64"]
formats = ["installer", "msi"]
```

Such a package describes your project in the tables of Windows, and Windows does all the work: it installs, repairs,
upgrades and removes the program, and undoes everything if something fails. Nothing of Installwerk is inside. Like all
other forms, it can be built on every system.

## How it differs from the installer

| | Installer | MSI package |
|---|---|---|
| Is for | one person or everyone | always everyone, with administrator rights |
| Wizard | yes | no, Windows only shows the progress |
| Components and options | people choose | your suggestions, unless an administrator chooses others |
| [Questions of your own](recipes.md#questions-of-your-own) | people answer | your default answers |
| New versions | [updates](publishing.md#updates) | the company distributes the next package |
| Other software | is installed as well | has to be distributed separately |

- **Texts** such as names of shortcuts are in the first language of your project, because a package only has one.
- **Files with `fill = true`** are filled in while building. If one of them contains the path of a folder, the package
  insists on the usual folders of Windows and refuses to install the program anywhere else.
- **Commands** run with the rights of the system, and nobody is logged in for them. Every result other than zero counts
  as a failure, unless the command is `optional`.
- **Files for a single person**, for example in `{home}` or `{documents}`, are left out. Values in the registry whose key
  begins with `HKCU` only reach the person who installs the package. When a company distributes it, that is nobody.

`installwerk check` points out what a package cannot do.

## For administrators

| What to do | Command |
|---|---|
| Install without any questions | `msiexec /i Acme-Notes-Setup-1.4.0-windows-x64.msi /qn /norestart` |
| Use another folder | add `INSTALLDIR="D:\Programs\Acme Notes"` |
| Choose the parts | add `ADDLOCAL=Main,manual` |
| Install all parts | add `ADDLOCAL=ALL` |
| Write a log | add `/l*v log.txt` |
| Repair | `msiexec /fa FILE /qn /norestart` |
| Remove | `msiexec /x FILE /qn /norestart` |

If the program is open, Windows closes it and does not ask the person who uses it. The program gets the same message as
when the computer shuts down, so it can save its data. If it stays open, its files are replaced when the computer starts
the next time, and the exit code is `3010`. Without `/norestart`, Windows would restart the computer right away.

`Main` is the program itself. Every component and every option of the project is a part of its own. It has the name of
its `id`, with an underscore instead of every other sign. The options for shortcuts are called `shortcut_menu`,
`shortcut_desktop` and `shortcut_autostart`. Folder and parts stay the same for the next version.

**Settings** (`keep = true`) are never replaced, and they stay when the program is removed.

### Group policies

1. Put the package into a folder on the network that all computers can read.
2. Open *Computer Configuration → Policies → Software Settings → Software installation*.
3. Choose *New → Package*, enter the path on the network and choose *Assigned*.

The program is installed when the computers start the next time. For a new version, add its package in the same way.
Windows recognises that it replaces the old one.

### Intune

Add the package as a *line-of-business app*. Intune reads the name, the version and the commands from it.

## Versions

Windows compares three numbers, up to 255.255.65535. `installwerk check` tells if yours does not fit.

- Years become shorter: `2026.12.24` is `26.12.24` in the package.
- `2.0.0-beta.1` counts as `2.0.0`. So the finished version replaces it, but it could also be the other way round.
- A package with the same version replaces the one that is installed, for example after another build.
- Nobody gets an older version by mistake. With `allow_downgrade = true` in the section `[install]`, that is possible.

## If people have used the installer before

If the installer has installed the program for everyone, the package removes it first. The folder and the settings stay.
What somebody has installed only for themselves stays as it is, because it belongs to them.

It is better not to use the installer for everyone on a computer that already has the package. Windows does not know
that both are the same program, and removing one of them would take the files of the other along.

## Signature

The command for Windows in the section [`[signing]`](publishing.md#signatures) signs packages as well. `signtool` and
its free counterpart `osslsigncode` can do that.
