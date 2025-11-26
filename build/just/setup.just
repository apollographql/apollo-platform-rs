# Setup and scaffolding recipes

# Scaffold a new crate with standard structure
new-crate name:
    #!/usr/bin/env bash
    set -euo pipefail

    if [ -d "{{name}}" ]; then
        echo "Error: Directory '{{name}}' already exists"
        exit 1
    fi

    echo "Creating crate '{{name}}'..."

    # Create directory structure
    mkdir -p "{{name}}/book/src"
    mkdir -p "{{name}}/src"

    # Create justfile
    cat > "{{name}}/justfile" << 'JUSTFILE'
    # justfile for {{name}}

    import "../build/just/common.just"

    # List available recipes
    default:
        @just --list
    JUSTFILE

    # Create book.toml
    cat > "{{name}}/book/book.toml" << 'BOOKTOML'
    [book]
    title = "{{name}}"
    authors = ["Apollo Platform Team"]
    language = "en"

    [build]
    build-dir = "build"

    [output.html]
    default-theme = "rust"
    preferred-dark-theme = "ayu"
    git-repository-url = "https://github.com/apollographql/apollo-platform-rs"
    additional-css = ["assets/mermaid.css"]
    additional-js = ["assets/mermaid.js"]

    [output.html.fold]
    enable = true
    BOOKTOML

    # Create symlink to shared assets
    ln -s ../../build/book/assets "{{name}}/book/assets"

    # Create SUMMARY.md
    cat > "{{name}}/book/src/SUMMARY.md" << 'SUMMARY'
    # Summary

    [Introduction](./index.md)
    SUMMARY

    # Create index.md
    cat > "{{name}}/book/src/index.md" << 'INDEX'
    # {{name}}

    TODO: Add documentation here.
    INDEX

    # Create lib.rs
    cat > "{{name}}/src/lib.rs" << 'LIBRS'
    //! {{name}}
    LIBRS

    echo "Created crate '{{name}}' with standard structure"
    echo ""
    echo "Next steps:"
    echo "  1. Add to workspace Cargo.toml"
    echo "  2. Update {{name}}/src/lib.rs"
    echo "  3. Update {{name}}/book/src/ documentation"
