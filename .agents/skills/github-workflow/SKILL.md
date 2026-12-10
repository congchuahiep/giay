---
name: github-workflow
description: Start an issue on a branch, plan before coding, and review the diff in the thread before landing
---

# GitHub workflow

`/github-workflow #<issue>` starts an issue on a branch and moves it to In Progress. The Delta thread is the review surface. There is no pull request.

## Working style

- Use the current thread when the developer keeps working on related issues. Do not open a new thread per issue unless the developer asks.
- Use the local checkout. Do not create a worktree per issue; a Rust build for this project needs about 10 GB.
- A branch may carry several related issues. Run `/github-workflow #<issue>` again and keep the same branch.

## Rules

- Never commit to `main` directly.
- Never commit without the developer asking. Leave changes in the working tree so they can read `git diff`.
- Never merge a branch into `main` without the developer asking.
- Never push a branch or open a pull request.
- Never move an issue to Done. The developer decides when an issue is finished.
- An issue is a starting point, not a final spec. When the code disagrees with the issue, change the issue.

## 1. Start the issue

```bash
gh issue view <number> --repo congchuahiep/giay
git switch -c <type>/<slug> origin/main
```

Types: `feat`, `fix`, `refactor`, `docs`, `chore`.

Move the issue to In Progress:

```bash
gh project item-list 6 --owner congchuahiep --limit 100 --format json \
  --jq '.items[] | select(.content.number == <number>) | .id'
gh project item-edit --id <item-id> \
  --project-id PVT_kwHOBCCaKc4BvLew \
  --field-id PVTSSF_lAHOBCCaKc4BvLewzhtMqsc \
  --single-select-option-id 47fc9ee4
```

## 2. Plan before coding

Do not edit files yet. Reply with:

- The files to add, change or delete.
- The API or data shape that changes.
- The tests to add.
- What stays out of scope.

Wait for the developer to approve the plan. If the developer changes the plan, reply with the revised plan and wait again.

## 3. Implement without committing

Write the code and run:

```bash
cargo fmt --all -- --check
cargo test --workspace -j 1
bun run check
```

Leave the result in the working tree. Report `git status --short` and a short `git diff --stat`, and describe the user-visible change. Do not run `git add` or `git commit`.

## 4. Review loop

The developer reviews the diff in the thread, with comments and review subthreads. Repeat step 3 until the developer says the code is good.

## 5. Commit when asked

Only after the developer says the code is good:

```bash
git add -A
git commit -m "<subject>"
```

Do not push the branch and do not open a pull request. The branch stays local.

## 6. Land with the land skill

Landing is a separate skill. Run `land` only after the developer asks to land.

## Example

`/github-workflow #3` for `Add the checkbox list item`.

1. Read issue #3, `git switch -c feat/checkbox origin/main`, move #3 to In Progress.
2. No file edits yet. Reply with: add `crates/plugins/list/src/checkbox.rs`, add `checked` to the list attrs, render the box in the list plugin, and add a click test. Wait for approval.
3. The developer adds keyboard toggle to the plan. Reply with the revised plan and wait again.
4. Approved. Write the code, run the checks, and report `git status` and `git diff --stat`. Do not commit.
5. The developer comments on the checkbox line in the diff. Fix it and report again. Repeat until the developer says the code is good.
6. The developer says to commit. Commit on `feat/checkbox`. Do not push and do not open a pull request.
7. The developer says to land. Run the `land` skill.