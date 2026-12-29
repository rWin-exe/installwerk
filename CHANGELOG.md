# Changelog

All notable changes are listed here. The project follows [Semantic Versioning](https://semver.org).

## Unreleased

- **MSI packages for companies.** With the new form `msi`, a project also becomes a package for Windows Installer, which
  group policies, Intune and similar tools distribute to many computers. Windows itself installs, repairs, upgrades and
  removes the program, and undoes everything after a failure. Administrators can choose the folder and the components.
  Like all other forms, it can be built on every system. [What is different there](docs/msi.md).

## 1.5.0 – 29 December 2026

- **44 languages, also from right to left.** New are Arabic, Bengali, Bulgarian, Catalan, Croatian, Estonian,
  Hebrew, Hindi, Indonesian, Latvian, Lithuanian, Malay, Persian, European Portuguese, Serbian (in both
  alphabets), Slovak, Slovenian, Thai, Urdu and Vietnamese. Installers of projects that do not list their
  `languages` offer them after the next build.
- **The Studio speaks all of them too.** Before, it knew English, German and Spanish.
- For Arabic, Persian, Hebrew and Urdu, the text is written from right to left and the whole window is mirrored.
- **`installwerk test` tries finished installers** before others do: it installs the program, repairs it, upgrades it from an
  older version if there is one, removes it, and says what is left behind. That finds commands without an `undo` and
  settings that do not survive an upgrade, and it fits into continuous integration. [How it works](docs/guide.md#before-you-publish).
- **`installwerk import` takes over scripts of Inno Setup and NSIS.** It writes a project with everything that has a
  counterpart, lists the rest with its line, and suggests a command that removes the program of the old installer. The
  Studio opens such scripts as well. [How it works](docs/moving.md).
- `exclude` knows `./name` for something that is directly in the folder. `name` alone still counts in every folder.
- **Upgrades keep every file of the new version.** Before, an upgrade could delete the program if its folder was chosen
  under another name, for example through a link or in other case, or if a file or a menu entry was only renamed in
  case. A file may also become a folder in a later version, and the other way round.
- **Nothing is removed by mistake.** *Remove* in the installer asks first, just like the uninstaller. On the command line,
  `--dry-run` shows what uninstalling would delete. Before, an uninstaller with `--silent` ignored it and really removed
  the program, and so it did with `--list`, `--verify`, `--extract` and `--licenses`, which it refuses now.
- **No work is lost without a warning.** *Close it for me* only asks programs to close. Before, it ended them by force
  after ten seconds, even while they were asking whether to save something. Now people have to insist, and are told
  what that means.
- **Easier to see, to hear and to use without a mouse.** Fields and boxes have clear edges, and writing on every accent
  colour can be read; for that, some colours become a little darker. Dialogs take the focus of the keyboard and give
  it back. Screen readers say new pages, progress, results and mistakes by themselves, and know the explanation of
  every control.
- **No installer ends without a word any more.** If the window cannot be opened on Linux or FreeBSD, the installer asks in
  a terminal, and opens one if it was started on the desktop. Before, it crashed if the library `libxkbcommon-x11` was
  missing, which small desktops do not have. The packages of Installwerk itself require it now for the Studio.
- After a failure that was undone, *Try again* starts another attempt. Missing space is pointed out before the
  installation begins, and the overview at the side shows which step has failed.
- Commands and variables for a single user are found in every shell. Before, the first upgrade removed them again, and
  bash and zsh did not see them if they had files of their own. What several programs share stays until the last one is
  uninstalled.
- An installation goes on if another program is uninstalled at the same moment and takes the empty folder around both with
  it. An empty program folder no longer stays on Windows if a command has just run in it, and neither does the uninstaller
  if a virus scanner is just looking at it.
- Installers no longer wait for programs that a command leaves running in the background. They give up a download that
  has fallen silent, and start services again that were running before an upgrade.
- A search for updates without a connection is repeated soon. Before, it counted as the one of the day. Linux computers
  with ARM processors are no longer offered installers that they cannot start.
- Only the user who installs something can read the log, and nobody else can redirect it.
- Files with braces in their names no longer break installers, and packages no longer lack them.
- Programs whose name has another alphabet get an ID that can be used, a folder of their own on Linux and complete
  descriptions for package managers.
- `rename` knows placeholders such as `{version}`. A new name that leads out of the folder is a mistake.
- `installwerk texts` prints valid TOML in every language, and so do the corrections that are suggested.
- ZIP archives can be larger than 4 GB and contain more than 65,535 files.
- The Studio starts in the language of the computer on Windows and macOS as well. Saving keeps line breaks, rights and
  links of the project file. It says so if a test installer cannot be started, does not replace an example that somebody
  has changed, and checks large projects three times as fast.

## 1.4.0 – 28 December 2026

- **Packages for three more distributions:** PisiLinux (`pisi`), Gentoo (`gpkg`) and Slackware (`slackware`). Like all
  others, they are written without any tools of these systems, bring services along, keep changed settings and tell
  new installations from upgrades. [What is different there](docs/publishing.md#packages).
- Packages for Slackware name everything that the program needs and that is not installed, because its package manager
  does not know any dependencies.
- Installwerk itself is available as a package for these systems as well.
- Requirements of RPM packages can name alternatives, such as `(python3-pillow or python3-Pillow)`, because Fedora and
  openSUSE do not always agree on a name.

## 1.3.1 – 28 December 2026

- Installwerk looks for new versions of itself once a day and offers them in a window. Nothing is installed without
  asking, and people can switch it off when they install Installwerk. Packages are still updated by their package
  manager. Whoever has an older version installs this one by hand.
- Several programs can be installed at the same moment. Before, most of the installers failed if they needed the same
  new folder, for example the one for menu entries of a fresh account, and in rare cases also because another one was
  just ending.
- What commands with `on = "install"` have done is taken back when uninstalling, even after upgrades and repairs.
  Before, the first upgrade or repair forgot about it.
- Commands with `on = "upgrade"` no longer run for a repair. A component or an option that is chosen later counts as a
  new installation for its commands.
- Packages for Linux and FreeBSD respect `on` as well. Before, these commands ran every time.
- Whoever has waited for another installation of the same program always has a journal of its own, so that everything
  can be undone after a power failure.
- On Linux, macOS and FreeBSD, installers of required software also start if another program is being started at the same
  moment.
- Projects whose file types or links have no application bundle on macOS can be built again; there is only a hint. Signed
  applications that already contain them no longer get a warning.
- On macOS, file types and links that depend on a component or an option are left out with a hint, unless the whole
  application depends on the same choice. Before, people got them no matter what they had chosen.
- The project only warns about file names that are really the same. Files with different endings are no problem.
- The project no longer warns about an unused component that only matters for another system.
- The Studio is completely available in Spanish. Before, more than half of the texts were still in English.
- In the Studio, the form of a project with commands no longer covers the preview. Alternatives that need more space
  than there is are shown as a list.
- `installwerk man` prints a single page about all commands. Before, it referred to pages that do not exist. Like
  `installwerk completions`, it no longer fails if only the beginning of the output is read.
- A part of a project with updates can be built alone, for example packages for Alpine Linux in a second step. Without
  that, the release workflow failed as soon as the secret `INSTALLWERK_KEY` was set.
- `zbus`, which the Studio and the installers for Linux use for screen readers, is updated to 5.19.1 because of
  [RUSTSEC-2026-0724](https://rustsec.org/advisories/RUSTSEC-2026-0724). They no longer contain `skrifa` twice.
- The release workflow only has the secret `INSTALLWERK_KEY` after everything is compiled, so no dependency can read it
  at that point.

## 1.3.0 – 27 December 2026

- File types and link schemes are written into the Info.plist of macOS application bundles. Signed bundles keep
  their signature and get a warning instead.
- Commands can run only for a new installation or only for an upgrade with `on = "install"` or `on = "upgrade"`.
- The Studio speaks Spanish as well, and adding further languages is one file in `crates/studio/lang`.
- The command line prints shell completions (`installwerk completions`) and a manual page (`installwerk man`).
- The project warns when several systems share one file name and would overwrite each other.
- Software detection resolves paths with the scope and answers of the installation, also for user installations.
- Desktop cache files such as `intent.cache` are removed together with the folder, and Windows reserved names are
  checked completely.
- The release workflow also starts when `Cargo.toml`, `CHANGELOG.md`, the builder, core, CLI or examples change,
  and switches updates on when the `INSTALLWERK_KEY` secret is set.
- German documentation is complete, GitHub Actions are pinned to commit checksums, Dependabot is configured and
  `cargo deny` checks advisories, licences and sources in CI.
- Dependencies updated, including `skrifa` 0.50, `windows` and `windows-sys` 0.101, `walkdir` 3,
  `getrandom` 0.4, `miniz_oxide` 0.9 and `clap_mangen` 0.3.

## 1.2.0 – 24 December 2026

- **FreeBSD** is the fourth system, for version 14 and later on Intel, AMD and ARM processors. It gets the same
  installers with the same wizard, portable archives, and packages for `pkg`. The Studio and the command line run
  there as well.
- **Packages for more package managers:** Arch Linux and Manjaro (`pacman`), Void Linux (`xbps`), Solus (`eopkg`) and
  Alpine Linux (`apk`). Installwerk itself is available for all of them.
- The Studio only offers the forms that fit the chosen systems.
- Where `sudo` is missing, the text mode asks for the password with `doas`.
- `.deb` and `.rpm` packages can be built again for projects that use `{delete_settings}`. Package managers keep the
  settings, so it always becomes `false` there.
- `.rpm` packages of programs that also run on very old systems no longer ask for a version of glibc that does not
  exist.

## 1.1.0 – 24 December 2026

- Silent installers no longer stop with exit code 7 because a service of the program is running. Services do not
  count as open programs any more, neither while upgrading nor while uninstalling.
- Commands that take something back learn whether people want to get rid of their settings as well:
  `{delete_settings}` in the arguments of `undo` becomes `true` or `false`. Programs without settings no longer ask
  about them.
- Commands can ask for a restart of the computer: on Windows with the result 3010, on Debian and Ubuntu with the
  file `/run/reboot-required`.
- When a command fails, the window shows what it has written to its error output, without the path of the program.
  The log still contains both.
- The three choices about programs that are still open no longer overlap in languages with long words.
- Uninstalling on Windows waits until the program of a service has really ended. Its folder no longer stays.
- Deselecting a component later also takes back what its commands have done, as long as its files are still there.
  Before, for example a service that a program sets up itself stayed behind without its program.
- When an upgrade fails, the commands of the installed version run again as soon as its files are back. Before, their
  effect was gone, for example a service that a program sets up itself.

## 1.0.0 – 24 December 2026

The first release.

### Building

- One readable project file, `installwerk.toml`, for Windows, macOS and Linux
- A new project fills itself in: program folder, name, version, main program, icon and licence are found
- **Studio:** a visual editor with the real installer as live preview, explained mistakes and quick fixes, in
  English and German
- **Command line:** `new`, `check`, `build`, `key`, `texts` and `schema`
- Installers for all systems from every system; the same project always gives exactly the same files
- Portable archives, disk images for macOS, `.deb` and `.rpm` packages, all without tools of the systems
- Signatures with any program, including the uninstaller
- Descriptions for WinGet, Homebrew and Scoop
- An action for GitHub

### Installing

- Modern wizard in light and dark, guided or as a single page, in 23 languages, usable with the keyboard and
  with screen readers; it needs no graphics acceleration
- Text mode for servers, silent mode with answers from a file
- For one person without administrator rights, or for everyone; only the part that needs the rights gets them
- Components, options and pages with questions of the project
- Shortcuts, file types, links, terminal commands, environment variables, registry values, background services
  and commands
- Required software is found, loaded, checked and installed first
- Upgrades in place, repair, and a clean uninstaller
- Whatever goes wrong or is cancelled is undone completely

### Updating

- Installed programs find new versions, check their signature and install them, with nothing but ordinary web
  space behind it
