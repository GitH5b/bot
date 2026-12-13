#!/usr/bin/env bash

set -uo pipefail

if [[ -z "${DISCORD_TOKEN:-}" ]]; then
  echo "DISCORD_TOKEN must be set before starting the bot." >&2
  exit 1
fi

cargo build --release

stop_requested=0
bot_pid=""

shutdown() {
  stop_requested=1
  if [[ -n "$bot_pid" ]]; then
    kill -TERM "$bot_pid" 2>/dev/null || true
  fi
}

trap shutdown INT TERM

while (( ! stop_requested )); do
  ./target/release/vesper-guard &
  bot_pid=$!
  wait "$bot_pid" || true
  bot_pid=""

  if (( stop_requested )); then
    break
  fi

  echo "Bot stopped; restarting in 5 seconds."
  sleep 5
done
