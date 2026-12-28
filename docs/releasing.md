# Releasing Installwerk

For people who maintain Installwerk itself.

1. Enter the new version in `Cargo.toml` (`[workspace.package]`), and describe the changes in `CHANGELOG.md` in a
   section such as `## 1.1.0 – 1 February 2027`.
2. Push both to `main`. The workflow *Release* builds the programs for every system, packs them with Installwerk
   itself, installs the result on each system and creates a **draft** of the release with this section as its
   text. Nobody else sees the draft, and further changes of the programs update it.

   | What | Where it is tried |
   |---|---|
   | Installers for Windows, macOS and Linux | on computers with these systems |
   | Packages for Linux | in containers with each distribution, by its own package manager |
   | Installer and package for FreeBSD | in virtual machines with the latest version of FreeBSD 14 and 15 |

   Nobody tries the files for Windows and FreeBSD on ARM processors, nor the package of Arch Linux for them.

3. When all checks are green, open the draft on the page *Releases*, look at it, and choose *Edit* and *Publish
   release*. GitHub sets the tag `v1.1.0` then, and `v1` for everyone who uses the [action](../action.yml). A
   published release never changes again.
4. `descriptions.zip` in the release contains the descriptions for WinGet, Homebrew and Scoop. Hand them in at
   the collections of these package managers.

## Packages for Alpine Linux

They contain other programs than all other files for Linux, because Alpine Linux has its own C library. The workflow
builds these programs as well and exchanges the ones for Linux for them, after everything else has been packed.

## Signatures and updates

Updates switch on as soon as the key exists; signatures still need the certificate secrets of the owner.

- **Signatures:** add `[signing]` to `setup/installwerk.toml` and store the certificate as secret of the
  repository. The packages are put together on Linux, so the program for signing has to run there.
- **Updates:** the public half of the key is in `setup/installwerk.toml`, and the contents of the key file are the secret
  `INSTALLWERK_KEY`. Keep a copy of this file in a safe place: installed programs only accept updates with this key, so
  it cannot be replaced. If the secret does not belong to the public half, the release workflow stops. The
  release workflow imports it, switches updates to `"daily"`, takes the news from the changelog, and uploads the
  `.update.json` feed together with the installers. Without the secret, updates stay off, and the run shows a warning.
  To try it, start the workflow *Release* by hand on another branch than `main`; that never creates a draft.
