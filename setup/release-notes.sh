#!/bin/sh
# Prints the text for the page of a release: what to download, and what is new.
# Usage: setup/release-notes.sh VERSION https://github.com/OWNER/NAME
set -e
version=$1
file="$2/releases/download/v$version/Installwerk-Setup-$version"
cat <<END
| Your system | Download |
|---|---|
| Windows 10 and later | [Installer]($file-windows-x64.exe) · [for ARM processors]($file-windows-arm64.exe) |
| macOS 11 and later | [Disk image]($file-macos.dmg) |
| Linux since 2018 | [Installer]($file-linux-x64.run) · [for ARM processors]($file-linux-arm64.run) · \`.deb\` and \`.rpm\` in the list of files |

The files are not signed yet, so the systems ask before they open them for the first time. On Windows, choose *More info* and *Run anyway*; on macOS, *System Settings → Privacy & Security → Open Anyway*. On Linux, the \`.run\` file has to be allowed to run first, in its properties or with \`chmod +x\`.
END
# The section of this version. The page shows line breaks as they are, so wrapped lines get joined.
awk -v version="$version" '
  /^## / { wanted = ($2 == version); next }
  !wanted { next }
  /^  [^ ]/ { sub(/^ +/, ""); line = line " " $0; next }
  { if (started) print line; line = $0; started = 1 }
  END { if (started) print line }
' CHANGELOG.md
