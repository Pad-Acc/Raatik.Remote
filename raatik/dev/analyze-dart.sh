#!/usr/bin/env bash
# Fails on Dart errors (not warnings or infos) in flutter/lib and flutter/test.
# Needs `dart` on PATH, resolved packages and the generated bridge files.
set -uo pipefail
cd "$(dirname "$0")/../../flutter" || exit 1

out=$(dart analyze --no-fatal-warnings --format=machine lib test 2>&1)
status=$?
# 0: no errors, 3: errors. Anything else means the analyzer itself did not run properly.
if [ "$status" -ne 0 ] && [ "$status" -ne 3 ]; then
  echo "$out"
  echo "dart analyze failed with exit code $status"
  exit 1
fi

all=$(grep '^ERROR|' <<<"$out")
if [ "$status" -eq 3 ] && [ -z "$all" ]; then
  echo "$out"
  echo "dart analyze reported errors that this script could not read"
  exit 1
fi
# Upstream's web-only call: the function exists only in a web build with a newer Flutter.
known="\|UNDEFINED_FUNCTION\|.*[/\\]web_model\.dart\|.*'createImageFromTextureSource'"
errors=$(grep -Ev "$known" <<<"$all")
if [ -n "$errors" ]; then
  echo "$errors"
  echo "Dart errors: $(wc -l <<<"$errors")"
  exit 1
fi
echo "No Dart errors."
