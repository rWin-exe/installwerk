# Releasing Installwerk

For people who maintain Installwerk itself.

1. Enter the new version in `Cargo.toml` (`[workspace.package]`), and describe the changes in `CHANGELOG.md` in a
   section such as `## 1.1.0 – 1 February 2027`.
2. Push both to `main`. The workflow *Release* builds the programs for every system, packs them with Installwerk
   itself, installs the result on each system and creates a **draft** of the release with this section as its
   text. Nobody else sees the draft, and further changes of the programs update it.
3. When all checks are green, open the draft on the page *Releases*, look at it, and choose *Edit* and *Publish
   release*. GitHub sets the tag `v1.1.0` then, and `v1` for everyone who uses the [action](../action.yml). A
   published release never changes again.
4. `descriptions.zip` in the release contains the descriptions for WinGet, Homebrew and Scoop. Hand them in at
   the collections of these package managers.

## Signatures and updates

Both are prepared but switched off, because they need secrets that only the owner has.

- **Signatures:** add `[signing]` to `setup/installwerk.toml` and store the certificate as secret of the
  repository. The packages are put together on Linux, so the program for signing has to run there.
- **Updates:** `installwerk key setup` creates the key. Add `updates = "manual"` to `[publish]`, store the
  contents of the key file as the secret `INSTALLWERK_KEY`, and pass it on to the step that runs
  `installwerk build setup`.
