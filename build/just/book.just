# mdbook documentation recipes

# Build mdbook documentation (pass crate path, or omit for current directory)
book crate=".":
    mdbook build {{crate}}/book

# Serve mdbook documentation with hot reload (pass crate path, or omit for current directory)
book-serve crate=".":
    mdbook serve {{crate}}/book --open --port 3001

# Lint mermaid diagrams for syntax errors
lint-mermaid:
    #!/usr/bin/env bash
    set -euo pipefail
    echo "Checking mermaid diagrams for syntax errors..."

    # Check if mmdc (mermaid-cli) is installed
    if ! command -v mmdc &> /dev/null; then
        echo "ERROR: mmdc (mermaid-cli) not found. Install with: npm install -g @mermaid-js/mermaid-cli"
        exit 1
    fi

    # Find all .mmd files
    mermaid_files=$(find . -name "*.mmd" -type f)

    if [ -z "$mermaid_files" ]; then
        echo "No mermaid files found"
        exit 0
    fi

    # Create a temp file for output
    tmpfile=$(mktemp /tmp/mermaid-lint.XXXXXX.svg)
    trap "rm -f $tmpfile" EXIT

    errors=0
    for file in $mermaid_files; do
        echo "Checking $file..."

        # Check for unescaped angle brackets (will be interpreted as HTML)
        # Look for patterns like <T>, <Arc<T>>, etc. that should use #lt; and #gt;
        if grep -qE '<[A-Za-z_][A-Za-z0-9_]*>' "$file"; then
            echo "  ✗ Unescaped angle brackets in $file (use #lt; and #gt; instead of < and >)"
            grep -nE '<[A-Za-z_][A-Za-z0-9_]*>' "$file" | sed 's/^/    /'
            errors=$((errors + 1))
            continue
        fi

        if mmdc -i "$file" -o "$tmpfile" 2>&1; then
            echo "  ✓ Valid"
        else
            echo "  ✗ Syntax error in $file"
            errors=$((errors + 1))
        fi
    done

    if [ $errors -gt 0 ]; then
        echo ""
        echo "Found $errors file(s) with errors"
        exit 1
    fi

    echo ""
    echo "All mermaid diagrams are valid!"
