# Changelog

All notable changes are listed here. The project follows [Semantic Versioning](https://semver.org).

## Unreleased

Everything that is planned for version 1.0:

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
