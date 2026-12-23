#!/bin/sh
# Fails if a runtime exceeds the size budget. Usage: size.sh FOLDER BYTES
for file in "$1"/*; do
  size=$(wc -c < "$file")
  echo "$file: $size bytes, allowed are $2"
  [ "$size" -le "$2" ] || { echo "too large"; exit 1; }
done
