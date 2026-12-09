---
name: github-workflow
description: Start an issue, keep the Giấy project board in sync, and open a draft pull request
---

# GitHub workflow

Every issue starts on a branch and ends in a draft pull request. `main` only changes when the developer merges.

## Rules

- Never commit to `main`.
- Never merge a pull request.
- Never move an issue to Done. The developer decides when an issue is finished.
- A branch may carry several related issues.
- An issue is a starting point, not a final spec. When the code disagrees with the issue, change the issue and the pull request.

## 1. Read the issue

```bash
gh issue view <number> --repo congchuahiep/giay
```

## 2. Start the branch

```bash
git switch -c <type>/<slug> origin/main
```

Types: `feat`, `fix`, `refactor`, `docs`, `chore`.

When another related issue joins the branch, keep the same branch and update the pull request.

## 3. Move the issue to In Progress

```bash
gh project item-list 6 --owner congchuahiep --limit 100 --format json \
  --jq '.items[] | select(.content.number == <number>) | .id'
gh project item-edit --id <item-id> \
  --project-id PVT_kwHOBCCaKc4BvLew \
  --field-id PVTSSF_lAHOBCCaKc4BvLewzhtMqsc \
  --single-select-option-id 47fc9ee4
```

`47fc9ee4` is the `In Progress` option of the Giấy Roadmap project.

## 4. Commit on the branch

Run the checks before committing:

```bash
cargo fmt --all -- --check
cargo test --workspace -j 1
bun run check
```

The pre-commit hook runs them again.

## 5. Open the draft pull request

```bash
git push -u origin <branch>
gh pr create --draft --repo congchuahiep/giay --base main --head <branch> \
  --title "<commit subject>" \
  --body "$(cat <<'EOF'
## Issues
Closes #<number>

## What changed
...
EOF
)"
```

Use `Closes #N` for every issue the pull request finishes. Use `Part of #N` when the branch carries an issue that is still open.

## 6. Stop before merging

Report the pull request URL and wait. Do not merge, do not mark Done, do not delete the branch.