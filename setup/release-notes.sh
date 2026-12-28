#!/bin/sh
# Prints the text for the page of a release: what to download, and what is new.
# Usage: setup/release-notes.sh VERSION https://github.com/OWNER/NAME
set -e
version=$1
folder="$2/releases/download/v$version"
setup="$folder/Installwerk-Setup-$version"
cat <<END
| Your system | Download |
|---|---|
| Windows 10 and later | [Installer]($setup-windows-x64.exe) · [for ARM processors]($setup-windows-arm64.exe) |
| macOS 11 and later | [Disk image]($setup-macos.dmg) |
| Linux since 2018 | [Installer]($setup-linux-x64.run) · [for ARM processors]($setup-linux-arm64.run) |
| FreeBSD 14 and later | [Installer]($setup-freebsd-x64.run) · [for ARM processors]($setup-freebsd-arm64.run) |

The files are not signed yet, so the systems ask before they open them for the first time. On Windows, choose *More info* and *Run anyway*; on macOS, *System Settings → Privacy & Security → Open Anyway*. On Linux and FreeBSD, the \`.run\` file has to be allowed to run first, in its properties or with \`chmod +x\`.

There is a package for the package manager of your system as well. Run the command in the folder with your downloads:

| Package for | Download | Install it with |
|---|---|---|
END

# One line: who it is for, the names of the files with an ordinary and an ARM processor, and the command.
package() {
  arm=${3:+ · [for ARM processors]($folder/$3)}
  echo "| $1 | [Package]($folder/$2)$arm | $4 |"
}
name=installwerk-$version
# Solus and PisiLinux count releases besides the version: 1.4.0 is number 1004000.
number=$(echo "$version" | awk -F. '{ print $1 * 1000000 + $2 * 1000 + $3 }')
package "Debian, Ubuntu, Linux Mint" "installwerk_${version}_amd64.deb" "installwerk_${version}_arm64.deb" \
  '`sudo apt install ./installwerk_*.deb`'
package "Fedora, Red Hat" "$name-1.x86_64.rpm" "$name-1.aarch64.rpm" '`sudo dnf install ./installwerk-*.rpm`'
package "openSUSE" "$name-1.x86_64.rpm" "$name-1.aarch64.rpm" \
  '`sudo zypper install --allow-unsigned-rpm ./installwerk-*.rpm`'
package "Arch Linux, Manjaro" "$name-1-x86_64.pkg.tar.zst" "$name-1-aarch64.pkg.tar.zst" \
  '`sudo pacman -U installwerk-*.pkg.tar.zst`'
package "Void Linux" "${name}_1.x86_64.xbps" "${name}_1.aarch64.xbps" \
  '`xbps-rindex -a installwerk-*.xbps`, then `sudo xbps-install -R . installwerk`'
package "Solus" "$name-$number-1-x86_64.eopkg" "" '`sudo eopkg install installwerk-*.eopkg`'
package "PisiLinux" "$name-$number-p2-x86_64.pisi" "" '`sudo pisi install installwerk-*.pisi`'
package "Gentoo" "$name-1.gpkg.tar" "$name-2.gpkg.tar" "[three commands]($2/blob/v$version/docs/publishing.md#gentoo)"
package "Slackware" "$name-x86_64-1.txz" "$name-aarch64-1.txz" \
  'as `root`: `upgradepkg --install-new installwerk-*.txz`'
package "Alpine Linux" "$name-r0.x86_64.apk" "$name-r0.aarch64.apk" \
  '`sudo apk add --allow-untrusted ./installwerk-*.apk`'
package "FreeBSD" "$name-freebsd-x64.pkg" "$name-freebsd-arm64.pkg" 'as `root`: `pkg install ./installwerk-*.pkg`'

# The page shows line breaks as they are, so every change has to be in one line.
sh "$(dirname "$0")/changes.sh" "$version"
