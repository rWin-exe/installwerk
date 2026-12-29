#!/bin/sh
# Installs a package with the package manager that it was made for, runs a command, and removes everything again.
# Usage: packages.sh PACKAGE NAME COMMAND. The folder with the sources is available as /source.
set -e
folder=$(realpath "$(dirname "$1")")
file=$(basename "$1")
name=$2
command=$3
volumes=

case "$file" in
*.deb)
  image=debian:stable-slim
  install="apt-get update -qq && apt-get install -qq -y ./$file"
  remove="apt-get purge -qq -y $name"
  ;;
*.rpm)
  image=fedora:latest
  install="dnf install -q -y ./$file"
  remove="dnf remove -q -y $name"
  ;;
*.pkg.tar.zst)
  image=archlinux:latest
  install="pacman -Sy --noconfirm && pacman -U --noconfirm $file && pacman -Qkk $name"
  remove="pacman -R --noconfirm $name"
  ;;
*.xbps)
  image=ghcr.io/void-linux/void-glibc-full:latest
  # Only packages in a repository can be installed, but any folder can become one.
  install="mkdir /repository && cp $file /repository && xbps-rindex -a /repository/$file"
  install="$install && xbps-install -S && xbps-install -y -R /repository $name && xbps-pkgdb $name"
  remove="xbps-remove -y $name"
  ;;
*.eopkg)
  image=silkeh/solus:base
  install="eopkg update-repo && eopkg install -y $file && eopkg check $name"
  remove="eopkg remove -y $name"
  ;;
*.pisi)
  image=pisilinux/chroot:base
  # A service runs the scripts of packages, and nobody else has started it here.
  install="mkdir -p /run/dbus /run/lock/subsys /run/lock/files.ldb && dbus-uuidgen --ensure && dbus-daemon --system"
  # The image only knows its own packages. If the server for all others does not answer, that is not counted as an error.
  server=https://stable2.pisilinux.org/pisi-index.xml.xz
  add="pisi add-repo stable $server; pisi list-repo | grep -q stable"
  install="$install && for try in 1 2 3 4 5; do $add && break; sleep 20; done"
  # Without the option, it would renew all of them first.
  install="$install && pisi install -y --ignore-safety $file && pisi check $name"
  remove="pisi remove -y $name"
  ;;
*.gpkg.tar)
  image=gentoo/stage3:latest
  # The recipes for all other packages are in an image of their own, which is the same for every processor.
  volumes="--volumes-from $(docker create --platform linux/amd64 gentoo/portage:latest)"
  place=/var/cache/binpkgs/app-misc/$name
  install="install -Dt $place $file && emaint binhost --fix && emerge --quiet --usepkg app-misc/$name"
  remove="CLEAN_DELAY=0 emerge --quiet --unmerge app-misc/$name"
  ;;
*.txz)
  image=aclemons/slackware:current
  install="upgradepkg --install-new $file"
  remove="removepkg $name"
  ;;
*.apk)
  image=alpine:latest
  install="apk verify --allow-untrusted $file && apk add --allow-untrusted ./$file"
  remove="apk del $name"
  ;;
*)
  echo "there is no package manager for $file"
  exit 1
  ;;
esac

echo "$file in $image"
# Without a language, the package manager of Solus stops at the first character that is not English.
docker run --rm -e LC_ALL=C.UTF-8 -v "$folder:/packages:ro" -v "$PWD:/source:ro" $volumes -w /packages "$image" sh -ec "
  $install
  $command
  $remove
  test ! -e /opt/$name || { ls -lR /opt/$name; exit 1; }
"
