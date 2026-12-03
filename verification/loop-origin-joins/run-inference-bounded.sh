#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/../.."
export PATH=/mnt/data/blitz-local/bin:$PATH
log=verification/loop-origin-joins/inference-bounded.log
: > "$log"
mapfile -t tests < <(cargo test --locked --offline --test inference -- --list 2>/dev/null | sed -n 's/^\([^ :][^:]*\): test$/\1/p')
printf 'TESTS=%s\n' "${#tests[@]}" >> "$log"
failed=0
for name in "${tests[@]}"; do
  timeout 65 cargo test --locked --offline --test inference "$name" -- --exact --test-threads=1 > verification/loop-origin-joins/inference-current.log 2>&1
  rc=$?
  printf '%s rc=%s\n' "$name" "$rc" >> "$log"
  if [ "$rc" -ne 0 ]; then failed=$((failed+1)); cat verification/loop-origin-joins/inference-current.log >> "$log"; fi
done
printf 'DONE failed=%s total=%s\n' "$failed" "${#tests[@]}" >> "$log"
exit "$failed"
