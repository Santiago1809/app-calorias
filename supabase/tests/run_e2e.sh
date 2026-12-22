#!/usr/bin/env bash
# Runs the ignored real-adapter end-to-end test against the local Supabase stack.
# Start the stack first (see docs/cloud-sync.md), then run this script.
set -euo pipefail
cd "$(dirname "$0")/../.."

status_env="$(supabase status -o env 2>/dev/null || true)"
if [[ -z "$status_env" ]]; then
  echo "Local Supabase is not running. Start it with: supabase start" >&2
  exit 1
fi
eval "$(printf '%s\n' "$status_env" | grep -E '^(API_URL|ANON_KEY|PUBLISHABLE_KEY|DB_URL)=' || true)"
export SOMA_SUPABASE_URL="${SOMA_SUPABASE_URL:-${API_URL:-http://127.0.0.1:54321}}"
export SOMA_SUPABASE_ANON_KEY="${SOMA_SUPABASE_ANON_KEY:-${ANON_KEY:-${PUBLISHABLE_KEY:-}}}"
if [[ -z "$SOMA_SUPABASE_ANON_KEY" ]]; then
  echo "Could not read the local publishable/anon key from supabase status" >&2
  exit 1
fi
flock /tmp/soma-build.lock cargo test -p calorias-core cloud_sync::e2e -- --ignored --nocapture
