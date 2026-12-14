#!/usr/bin/env bash
set -euo pipefail

test_name=arena_probe::arena_probe_reserved_vs_used_report
log=$(mktemp)
trap 'rm -f -- "$log"' EXIT
cargo llvm-cov "$@" --all-features --no-report --lib -- \
  --ignored --test-threads=1 --format pretty --color never --exact "$test_name" | tee "$log"
# Фильтр без совпадений тоже возвращает 0.
if [[ $(grep -Fxc "test $test_name ... ok" "$log") != 1 ]] ||
   ! grep -q '^test result: ok\. 1 passed; 0 failed; 0 ignored;' "$log"; then
  printf 'Expected exactly one successful run of %s\n' "$test_name" >&2
  exit 1
fi
