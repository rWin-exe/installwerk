# Roadmap

*[Deutsche Fassung](ROADMAP.de.md)*

This is the working plan for Installwerk. It is worked through from top to bottom; a milestone is
finished only when everything under "Done when" has been checked on real systems.

## Status

| # | Milestone | State |
|---|-----------|-------|
| 0 | Foundation | done |
| 1 | Project file | done |
| 2 | Package and engine | done |
| 3 | Setup wizard | done |
| 4 | Build anywhere | done |
| 5 | System integration | done |
| 6 | Studio, the visual editor | done |
| 7 | Requirements and custom pages | done |
| 8 | More package formats | done |
| 9 | Signing and updates | done |
| 10 | Version 1.0 | done |
| 11 | FreeBSD and more package managers | done |
| 12 | Trials and moving | done |

## Goal

One short, readable project file. One command, or one click. Finished installers for Windows, macOS,
Linux and FreeBSD, built on whichever of the four you happen to use.

**A first installer takes five minutes.** Point Installwerk at the folder that contains your
program, answer four questions, press *Build*. Everything else has a sensible default.

### Principles

1. **Simple things stay simple.** A working project needs a name, a version and a folder. No
   scripting language, no generated IDs, no list of every file.
2. **Safe by design.** Every change is written down before it is made. A failed or cancelled
   installation leaves the computer as it was. The uninstaller removes exactly what was installed
   and never deletes a folder blindly.
3. **One definition, every mode.** The same project drives the graphical wizard, the text mode for
   servers and the silent mode for automation.
4. **Small and self-contained.** Nothing has to be present on the target computer: no runtime, no
   graphics driver, no scripting host. The size budget is enforced in CI.
5. **Accessible from the start.** Keyboard, screen reader, high resolution and dark mode are part of
   the first version, not an afterthought.
6. **Everything is free.** There are no paid tiers and no feature gates.

### Deliberately out of scope

Licence keys and trial versions, virtualisation, a scripting language of our own, online component
stores, 32-bit systems, advertising or bundled offers. Ideas that only a few projects need belong
into a command that the installer runs, not into Installwerk itself.

## Architecture

```
 installwerk.toml ──► builder ──► runtime for the target + package ──► finished installer
        ▲                                     │
   Studio / CLI                               ├─ wizard     (window)
                                              ├─ text mode  (terminal, servers)
                                              ├─ silent     (automation)
                                              └─ uninstall / repair
```

| Crate | Task |
|-------|------|
| `core` | What builder and runtime share: package container, manifest, placeholders, languages |
| `ui` | Window, renderer, theme, widgets and the wizard itself |
| `runtime` | The program inside every installer: engine, rollback, uninstall, the three modes |
| `builder` | Reads and checks the project, compresses files, writes the output formats |
| `cli` | The `installwerk` command |
| `studio` | The visual editor; it shows the *real* wizard as live preview |

The reasons behind the larger choices are recorded in [docs/decisions.md](docs/decisions.md).

## Milestones

### 0 · Foundation

- [x] Repository, licence, contribution and security notes
- [x] Workspace, formatting and lint rules
- [x] Continuous integration on Windows, macOS and Linux

**Done when** an empty workspace builds and tests on all three systems.

### 1 · Project file

- [x] `installwerk.toml`: app, files, components, options, shortcuts, design, build
- [x] File patterns with excludes, resolved again on every build
- [x] Placeholders that mean the right thing on every system (`{app}`, `{desktop}`, `{data}` …)
- [x] Error messages with line, reason and a suggested fix
- [x] JSON Schema for completion and help in editors
- [x] `installwerk new` – inspects a folder and asks four questions
- [x] `installwerk check` – human-readable and as JSON lines

**Done when** a ten-line project passes, and every wrong project in the test collection produces a
message that names the line and the remedy.

### 2 · Package and engine

- [x] Package container: LZMA2 in parallel blocks, duplicate files stored once, checksums throughout
- [x] Plan first, then act: folders, files, links and rights as undoable steps
- [x] Journal written ahead of every step; rollback on error, cancel or power loss
- [x] Upgrade in place, removal of files the new version no longer ships, downgrade protection
- [x] Settings files of the user are never overwritten or deleted silently
- [x] Uninstall and repair from the installation record
- [x] Silent mode, documented exit codes, log file always on, `--dry-run`, `--list`, `--extract`, `--verify`

**Done when** a test interrupts an installation after *every single step* and the folder tree
afterwards is identical to the one before.

### 3 · Setup wizard

- [x] Own window layer with software rendering, no graphics driver needed
- [x] Theme: light, dark, accent colour, logo and banner; sharp at every scale factor
- [x] Pages: welcome, licence, installation type and folder, components, options, progress, finish
- [x] Two styles: *guided* (step by step) and *express* (one page, one click)
- [x] Fully usable with keyboard and screen reader
- [x] Languages with automatic detection and switching inside the wizard (English and German; more follow
  with milestone 10, when the texts are final)
- [x] Text mode with the same questions when there is no display
- [x] Image comparison tests for every page

**Done when** all pages are checked in light and dark, at 100 % and 200 %, in every language, and the
wizard can be completed without a mouse.

### 4 · Build anywhere

- [x] Windows: `.exe` with icon, version details and manifest, for x64 and ARM64
- [x] macOS: app bundle for Intel and Apple Silicon
- [x] Linux: one executable file for x64 and ARM64
- [x] Icons in all formats and sizes from one PNG
- [x] Same input, same output: reproducible builds
- [x] Continuous test: build on each system for all systems, then install, upgrade and uninstall there

**Done when** installers built on Linux, Windows and macOS install and uninstall cleanly on all three.

### 5 · System integration

- [x] Shortcuts in menu, desktop and autostart
- [x] File types and link schemes (`myapp://`)
- [x] `PATH`, environment variables, Windows registry
- [x] Background services on all three systems
- [x] Commands before and after installation, each with an optional counterpart for uninstalling
- [x] Running programs are detected by their exact path, closed on request
- [x] Just me or all users; only the engine runs with administrator rights, never the window
- [x] "Start now" launches the program with normal rights

**Done when** each entry has a test that installs, checks, removes and compares with the state before.

### 6 · Studio

- [x] Start page: new from folder, open, recent projects, example
- [x] Six areas: App, Files, Installation, Integration, Appearance, Build
- [x] Live preview with the real wizard; switch system, language, light and dark
- [x] Text view of the same file, comments and layout stay untouched
- [x] Problem list with jump to the field and one-click fixes
- [x] Build, test run without changes, test installation
- [x] Undo and redo, search across all settings
- [x] English and German

**Done when** a newcomer gets from a program folder to a working installer without documentation.

### 7 · Requirements and custom pages

- [x] Detect, download, verify and install required software; catalogue of common ones
- [x] Minimum system version, memory and disk space with clear messages
- [x] Custom pages: text, number, password, choice, folder, file, checkbox, with validation
- [x] Answers file: save, reuse, generate a template
- [x] Answers and folders filled into configuration files of any text format

### 8 · More package formats

- [x] Portable `.zip` and `.tar.gz`
- [x] `.deb` and `.rpm`, written without system tools; needed libraries are found automatically
- [x] `.dmg` with background image, also written without system tools
- [x] Manifests for the common package managers: WinGet, Homebrew, Scoop

### 9 · Signing and updates

- [x] Signing command for every tool, covering installer and uninstaller
- [x] macOS signing from every system, applications and disk images
- [x] Update feed as static files, signed; check, download and install from the installed program
- [x] Key handling that beginners cannot get wrong

### 10 · Version 1.0

- [x] Installwerk installs itself with Installwerk
- [x] Documentation with guide, reference and recipes, in English and partly in German
- [x] Ready-made action for continuous integration
- [x] Review of security, accessibility and translations
- [x] Stable project file: projects written for 1.0 keep working
- [x] Publish the first release

### 11 · FreeBSD and more package managers

- [x] FreeBSD as fourth system: installer with wizard, portable archive and `.pkg`, for x64 and ARM64
- [x] Its own places, services and rights; the Studio and the command line run there as well
- [x] Packages for Arch Linux, Void Linux, Solus and Alpine Linux, written without system tools
- [x] Packages for PisiLinux, Gentoo and Slackware
- [x] Installwerk itself is available in all of these forms
- [x] Continuous test: every package manager installs, checks and removes its package; all tests run on FreeBSD

**Done when** upgrades and removals keep the settings of the user with every package manager, and an
installer that was built on another system installs and uninstalls cleanly on FreeBSD.

## Risks and how they are handled

| Risk | Answer |
|------|--------|
| Virus scanners distrust unknown installers | No runtime packers, no hidden helper processes, one stable runtime binary per release, signing covers every part |
| Rights elevation is a target for attacks | Window and engine are separate processes; the engine checks the package again and trusts no writable folder |
| System behaviour differs | Every feature is tested on the real system in CI, not only simulated |
| The project grows too large | Size budget in CI, written list of things we do not do |
| Right-to-left scripts | The text engine of egui cannot do them, so a documented copy of it can (`vendor/epaint`); tests fail if an update loses it |

### 12 · Trials and moving

- [x] `installwerk test` – installs, repairs, upgrades and removes a finished installer, and tells what is left behind
- [x] `installwerk import` – turns scripts of Inno Setup and NSIS into projects, and lists what needs attention
- [x] A command that removes the program of the old installer first

**Done when** the trial finds files and settings that are left behind on all systems, and scripts of well-known programs
become projects that can be read without knowing the script.

### 13 · Companies

- [x] MSI packages for Windows, described in the tables of Windows and written without the tools of Microsoft
- [x] Components and options as features, any folder, and both stay for the next version
- [x] They replace what the installer has installed for everyone

**Done when** Windows installs, repairs, upgrades and removes such a package and leaves nothing behind but the settings,
no matter on which system it was built.
