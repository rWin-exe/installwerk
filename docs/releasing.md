# Releasing Installwerk

For people who maintain Installwerk itself.

1. Enter the new version in `Cargo.toml` (`[workspace.package]`) and describe the changes in `CHANGELOG.md`.
2. Commit, wait until all checks are green, and push a tag:

   ```sh
   git tag v1.0.0
   git push origin v1.0.0
   ```

3. The workflow *Release* builds the programs for every system, packs them with Installwerk itself, installs the
   result on each system and creates a **draft** of the release, with the section of this version from
   `CHANGELOG.md`. Look at it on the page *Releases* and publish it there. Until then, nobody else sees it.
4. `descriptions.zip` in the release contains the descriptions for WinGet, Homebrew and Scoop. Hand them in at
   the collections of these package managers.

5. The [action](../action.yml) for other projects is used as `rWin-exe/installwerk@v1`. Move that tag to the
   new version:

   ```sh
   git tag -f v1
   git push -f origin v1
   ```

The action always loads the latest published release.

## Signatures and updates

Both are prepared but switched off, because they need secrets that only the owner has.

- **Signatures:** add `[signing]` to `setup/installwerk.toml` and store the certificate as secret of the
  repository. The packages are put together on Linux, so the program for signing has to run there.
- **Updates:** `installwerk key setup` creates the key. Add `updates = "manual"` to `[publish]`, store the
  contents of the key file as the secret `INSTALLWERK_KEY`, and pass it on to the step that runs
  `installwerk build setup`.
