#!/usr/bin/env bash
set -euo pipefail

# Usage: prune-audit-logs.sh [log_dir] [compress_after_days] [delete_after_days]
LOG_DIR="${1:-/home/champsing/custom_apps/mercury/logs}"
COMPRESS_AFTER_DAYS="${2:-7}"
DELETE_AFTER_DAYS="${3:-30}"
DRY_RUN="${DRY_RUN:-0}"

if [ ! -d "$LOG_DIR" ]; then
    echo "prune-audit-logs: log directory not found: $LOG_DIR" >&2
    exit 0
fi

run() {
    if [ "$DRY_RUN" = "1" ]; then
        printf 'would run:'
        printf ' %q' "$@"
        printf '\n'
    else
        "$@"
    fi
}

# Compress *.log files older than COMPRESS_AFTER_DAYS days.
while IFS= read -r -d '' file; do
    run gzip -9 -f -- "$file"
done < <(find "$LOG_DIR" -type f -name '*.log' -mtime +"$COMPRESS_AFTER_DAYS" -print0)

# Delete *.log.gz files older than DELETE_AFTER_DAYS days.
while IFS= read -r -d '' file; do
    run rm -f -- "$file"
done < <(find "$LOG_DIR" -type f -name '*.log.gz' -mtime +"$DELETE_AFTER_DAYS" -print0)
