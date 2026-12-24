#!/bin/sh
# Runs programs in FreeBSD, inside of a virtual machine with the image that the project itself offers for tests.
#
#   freebsd.sh start 14            load the newest image of this version, start it and wait until it answers
#   freebsd.sh copy PATH...        copy files and folders to the same place over there
#   freebsd.sh sh COMMAND          run a command over there, in the folder of the same name
#   freebsd.sh run PROGRAM ARGS... copy a program and run it over there; Cargo can use this for tests
set -e
port=2222
options="-o BatchMode=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR"

# The machine only listens to this computer and lets everybody in without a password.
there() { ssh $options -o ConnectTimeout=10 -p $port root@127.0.0.1 "$@"; }
quoted() { printf "'%s' " "$(printf '%s' "$1" | sed "s/'/'\\\\''/g")"; }

start() {
  address=https://download.freebsd.org/releases/CI-IMAGES
  release=$(curl -fsSL --retry 3 "$address/" | grep -o "$1\.[0-9]*-RELEASE" | sort -V | tail -n 1)
  image="FreeBSD-$release-amd64-BASIC-CI-ufs.raw"
  folder="${TMPDIR:-/tmp}/freebsd-$1"
  mkdir -p "$folder"
  cd "$folder"
  if [ ! -f "$image" ]; then
    curl -fsSL --retry 3 --remote-name-all "$address/$release/amd64/Latest/{CHECKSUM.SHA256,$image.xz}"
    sum=$(sed -n "s/^SHA256 ($image.xz) = //p" CHECKSUM.SHA256)
    echo "$sum  $image.xz" | sha256sum -c
    xz -d -T0 "$image.xz"
    truncate -s 12G "$image"
  fi
  # With the help of the processor this takes seconds, otherwise minutes. If the first attempt does not lead
  # anywhere, there is a second one; only simple processors are imitated without mistakes.
  if [ -e /dev/kvm ] && [ ! -w /dev/kvm ]; then sudo chmod a+rw /dev/kvm; fi
  for speed in "kvm -cpu host" "tcg,thread=multi -cpu Nehalem"; do
    qemu-system-x86_64 -machine q35 -accel $speed -smp "$(nproc)" -m 4096 -display none -daemonize \
      -pidfile "$folder/pid" -serial "file:$folder/console.log" -device virtio-net-pci,netdev=net \
      -netdev "user,id=net,hostfwd=tcp:127.0.0.1:$port-:22" \
      -drive "file=$image,format=raw,if=virtio,cache=unsafe,snapshot=on" || continue
    end=$(($(date +%s) + 300))
    while [ "$(date +%s)" -lt "$end" ]; do
      if there uname -a 2>/dev/null; then return; fi
      sleep 2
    done
    tail -n 40 "$folder/console.log"
    kill "$(cat "$folder/pid")"
    sleep 2
  done
  return 1
}

copy() {
  for path; do
    path=$(realpath "$path")
    tar -C / --owner=0 --group=0 -czf - "${path#/}" | there tar -C / -xzf -
  done
}

case "$1" in
start) start "$2" ;;
copy) shift && copy "$@" ;;
sh) there "cd $(quoted "$PWD") && $2" ;;
run)
  shift
  copy "$1"
  command="LC_ALL=C.UTF-8"
  for name in $(env | sed -n 's/^\(INSTALLWERK_[A-Z_]*\)=.*/\1/p'); do
    command="$command $name=$(quoted "$(printenv "$name")")"
  done
  for word; do command="$command $(quoted "$word")"; done
  there "cd $(quoted "$PWD") && $command"
  ;;
*)
  echo "unknown: $1"
  exit 1
  ;;
esac
