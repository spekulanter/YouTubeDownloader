#!/bin/bash
# Runs a command. When it fails, the end of what it said goes to the page of the run on
# GitHub, which everybody can read; the whole log is only for people who are signed in.
set -o pipefail
log=$(mktemp)
"$@" 2>&1 | tee "$log"
code=$?
if [ "$code" -ne 0 ]; then
  echo "::error::$(tail -n 45 "$log" | tr -d '\r' | sed 's/%/%25/g' | awk '{ printf "%s%%0A", $0 }')"
fi
exit "$code"
