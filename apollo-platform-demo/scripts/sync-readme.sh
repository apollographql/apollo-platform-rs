#!/usr/bin/env bash
# Syncs README.md code references with actual source locations.
#
# Finds @readme:<marker> comments in source files and updates README.md
# with correct file paths and line numbers.
#
# Usage:
#   ./sync-readme.sh          # Update README.md in place
#   ./sync-readme.sh --check  # Check if README.md is in sync (for CI)
#
# Marker formats in source code:
#   // @readme:marker-name           - Single line reference
#   // @readme:marker-name:start     - Start of range
#   // @readme:marker-name:end       - End of range
#
# Reference format in README.md:
#   [text](<!---@readme:marker-name-->path/to/file.rs#L42)
#   [text](<!---@readme:marker-name-->path/to/file.rs#L10-L20)

set -euo pipefail

cd "$(dirname "$0")/.."

CHECK_MODE=false
if [[ "${1:-}" == "--check" ]]; then
    CHECK_MODE=true
fi

README="README.md"
SRC_DIR="src"

# Build marker index file (compatible with bash 3.x - no associative arrays)
markers_file=$(mktemp)
trap "rm -f $markers_file" EXIT

# Find all markers and write to temp file: "marker_name file:line"
grep -rn "@readme:" "$SRC_DIR" --include="*.rs" 2>/dev/null | while IFS=: read -r file line content; do
    if [[ "$content" =~ @readme:([a-zA-Z0-9_-]+):start ]]; then
        marker="${BASH_REMATCH[1]}"
        echo "${marker}_start $file:$line" >> "$markers_file"
    elif [[ "$content" =~ @readme:([a-zA-Z0-9_-]+):end ]]; then
        marker="${BASH_REMATCH[1]}"
        echo "${marker}_end $file:$line" >> "$markers_file"
    elif [[ "$content" =~ @readme:([a-zA-Z0-9_-]+) ]]; then
        marker="${BASH_REMATCH[1]}"
        echo "$marker $file:$line" >> "$markers_file"
    fi
done

# Debug: show found markers
if [[ "${DEBUG:-}" == "1" ]]; then
    echo "Found markers:" >&2
    cat "$markers_file" >&2
fi

# Helper function to look up a marker
lookup_marker() {
    local key="$1"
    grep "^${key} " "$markers_file" 2>/dev/null | head -1 | cut -d' ' -f2 || true
}

# Process README and update references
tmp_readme=$(mktemp)
trap "rm -f $markers_file $tmp_readme" EXIT

while IFS= read -r line; do
    # Match: [text](<!---@readme:marker-name-->path#Lnn) or [text](<!---@readme:marker-name-->path#Lnn-Lmm)
    if [[ "$line" =~ \]\(\<\!---@readme:([a-zA-Z0-9_-]+)--\> ]]; then
        marker="${BASH_REMATCH[1]}"

        # Check if this is a range marker
        start_val=$(lookup_marker "${marker}_start")
        end_val=$(lookup_marker "${marker}_end")
        single_val=$(lookup_marker "$marker")

        if [[ -n "$start_val" ]] && [[ -n "$end_val" ]]; then
            start_file="${start_val%%:*}"
            start_line="${start_val##*:}"
            end_line="${end_val##*:}"
            new_ref="${start_file}#L${start_line}-L${end_line}"
        elif [[ -n "$single_val" ]]; then
            file="${single_val%%:*}"
            line_num="${single_val##*:}"
            new_ref="${file}#L${line_num}"
        else
            echo "Warning: marker '$marker' not found in source" >&2
            echo "$line"
            continue
        fi

        # Replace the old reference with the new one
        updated_line=$(echo "$line" | sed -E "s|(\]\(\<\!---@readme:${marker}--\>)[^)]+\)|\\1${new_ref})|")
        echo "$updated_line"
    else
        echo "$line"
    fi
done < "$README" > "$tmp_readme"

# Check if anything changed
if ! diff -q "$README" "$tmp_readme" > /dev/null 2>&1; then
    if [[ "$CHECK_MODE" == "true" ]]; then
        echo "ERROR: README.md is out of sync with source code" >&2
        echo "Run 'just demo sync-readme' to update it" >&2
        diff -u "$README" "$tmp_readme" >&2 || true
        exit 1
    else
        mv "$tmp_readme" "$README"
        echo "README.md updated"
    fi
else
    echo "README.md is up to date"
fi
