# Troubleshooting

Common issues and their solutions.

## Commit Validation

### "Commit does not follow conventional format"

**Symptom:**
```
Commit abc1234 does not follow conventional format:
  Added new feature
```

**Cause:** Commit message doesn't match `<type>[scope][!]: <description>`

**Solutions:**

1. **Amend the commit:**
   ```bash
   git commit --amend -m "feat: add new feature"
   ```

2. **Interactive rebase for older commits:**
   ```bash
   git rebase -i origin/main
   # Change 'pick' to 'reword' for the commit
   ```

3. **Force push after fixing:**
   ```bash
   git push --force-with-lease
   ```

### "Type must be lowercase"

**Symptom:**
```
Commit abc1234 does not follow conventional format:
  FEAT: add feature
```

**Solution:** Use lowercase type: `feat: add feature`

---

## Breaking Change Detection

### "cargo-semver-checks detected breaking changes but no commits marked with '!'"

**Symptom:**
```
Error: cargo-semver-checks detected breaking changes in apollo-cache,
but no commits are marked with '!'.
```

**Cause:** Code changes break the public API but commits don't indicate this.

**Solutions:**

1. **Add '!' to the commit:**
   ```bash
   git commit --amend -m "feat(apollo-cache)!: remove deprecated method"
   ```

2. **If it's not actually breaking:** Review the cargo-semver-checks output. If it's a false positive, discuss with the team.

### "No previous release tag found"

**Symptom:**
```
No previous release tag found for apollo-new-crate. Skipping semver check.
```

**Cause:** This is the first release of the crate.

**Resolution:** This is expected behavior. No action needed.

### "Baseline failed to build"

**Symptom:**
```
Error: failed to compile baseline at apollo-cache@0.1.0
```

**Cause:** The code at the baseline tag doesn't compile.

**Solutions:**

1. **Check the tag exists:**
   ```bash
   git tag -l "apollo-cache@*"
   ```

2. **Try building at that tag:**
   ```bash
   git checkout apollo-cache@0.1.0
   cargo build -p apollo-cache
   ```

3. **Check for missing dependencies** or feature flag issues.

---

## Release Plan Issues

### "Crate not found in workspace"

**Symptom:**
```
Error: Crate 'apollo-foo' not found in workspace
```

**Cause:** Crate name doesn't match any workspace member.

**Solutions:**

1. **Check the crate name:**
   ```bash
   just list-crates
   ```

2. **Verify workspace membership** in root `Cargo.toml`.

### "No releases needed"

**Symptom:**
```
Release Plan

No releases needed.
```

**Cause:** No commits affecting the crate since last release.

**Solutions:**

1. **Check last tag** (release candidate tags such as `apollo-cache@0.2.0-rc.1` don't count as releases):
   ```bash
   git tag -l "apollo-cache@*" --sort=-v:refname | grep -v '@.*-' | head -1
   ```

2. **Check commits since tag:**
   ```bash
   git log apollo-cache@0.1.0..HEAD --oneline
   ```

3. **Verify commit scopes** match the crate name.

### "Circular dependency detected"

**Symptom:**
```
Error: Circular dependency detected in crates
```

**Cause:** Workspace has circular dependencies (shouldn't happen with Cargo).

**Resolution:** Review dependency structure. This indicates a configuration issue.

---

## Git Issues

### "Failed to get git log"

**Symptom:**
```
Error: Failed to get git log: fatal: bad revision 'origin/main..HEAD'
```

**Cause:** Remote reference doesn't exist or git history issue.

**Solutions:**

1. **Fetch from remote:**
   ```bash
   git fetch origin
   ```

2. **Check remote exists:**
   ```bash
   git remote -v
   ```

### "Failed to create tag"

**Symptom:**
```
Error: Failed to create tag: fatal: tag 'apollo-cache@0.2.0' already exists
```

**Cause:** Tag already exists.

**Solutions:**

1. **Delete existing tag:**
   ```bash
   git tag -d apollo-cache@0.2.0
   ```

2. **If pushed, delete remote tag:**
   ```bash
   git push origin :refs/tags/apollo-cache@0.2.0
   ```

---

## GitHub Actions Issues

### Workflow doesn't trigger

**Symptom:** Clicking "Run workflow" doesn't start the job.

**Solutions:**

1. **Check branch selection** - ensure correct branch is selected
2. **Check workflow syntax** - invalid YAML prevents execution
3. **Check permissions** - user needs write access

### "Permission denied" pushing

**Symptom:**
```
Error: failed to push some refs to 'github.com/...'
```

**Cause:** Branch protection or permission issues.

**Solutions:**

1. **Check branch protection rules**
2. **Ensure GITHUB_TOKEN has `contents: write`**
3. **Consider using a PAT** for elevated permissions

### cargo-semver-checks not found

**Symptom:**
```
Error: cargo-semver-checks: command not found
```

**Cause:** Tool not installed in CI environment.

**Solution:** Add installation step:
```yaml
- name: Install cargo-semver-checks
  run: cargo install cargo-semver-checks --locked
```

---

## Local Development Issues

### "Unable to find workspace root"

**Symptom:**
```
Error: Unable to find workspace root
```

**Cause:** Running from wrong directory.

**Solution:** Run from workspace root or specify `--workspace`:
```bash
cd /path/to/apollo-platform-rs
release-planner list
```

### Slow cargo builds

**Symptom:** Commands take a long time due to recompilation.

**Solutions:**

1. **Use release build for CLI:**
   ```bash
   cargo build -p release-planner --release
   ./target/release/release-planner list
   ```

2. **Use cargo cache:**
   ```bash
   cargo install sccache
   export RUSTC_WRAPPER=sccache
   ```

---

## Getting Help

If you can't resolve an issue:

1. **Check the logs** for detailed error messages
2. **Run with RUST_BACKTRACE=1** for stack traces
3. **Search existing issues** in the repository
4. **Open a new issue** with:
   - Command you ran
   - Full error output
   - Expected behavior
   - Environment details (OS, Rust version)
