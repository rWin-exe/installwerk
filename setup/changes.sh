#!/bin/sh
# Prints what the changelog says about a version, with every change in one line.
# Usage: setup/changes.sh VERSION [plain]
# With "plain", the notation for headings, links and code is left out, for places that only show text.
set -e
changes() {
  awk -v version="$1" '
    /^## / { wanted = ($2 == version); next }
    !wanted { next }
    /^  [^ ]/ { sub(/^ +/, ""); line = line " " $0; next }
    { if (started) print line; line = $0; started = 1 }
    END { if (started) print line }
  ' "$(dirname "$0")/../CHANGELOG.md"
}
if [ "$2" = plain ]; then
  changes "$1" | sed -e 's/\[\([^]]*\)\]([^)]*)/\1/g' -e 's/\*\*//g' -e 's/`//g' -e '/./,$!d' -e 's/^- /• /'
else
  changes "$1"
fi
