#!/bin/sh
# Installs a package with the package manager that it was made for, runs a command, and removes everything again.
# Usage: packages.sh PACKAGE NAME COMMAND. The folder with the sources is available as /source.
set -e
folder=$(realpath "$(dirname "$1")")
file=$(basename "$1")
name=$2
command=$3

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
docker run --rm -e LC_ALL=C.UTF-8 -v "$folder:/packages:ro" -v "$PWD:/source:ro" -w /packages "$image" sh -ec "
  $install
  $command
  $remove
  test ! -e /opt/$name || { ls -lR /opt/$name; exit 1; }
"
