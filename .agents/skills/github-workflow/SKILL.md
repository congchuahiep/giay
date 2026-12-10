---
name: github-workflow
description: Start an issue on a branch, plan before coding, lock the spec in the issue, and review the diff in the thread before landing
---

# GitHub workflow

`/github-workflow #<issue>` starts an issue on a branch and moves it to In Progress. The Delta thread is the review surface. There is no pull request.

## Working style

- Use the current thread when the developer keeps working on related issues. Do not open a new thread per issue unless the developer asks.
- Use the local checkout. Do not create a worktree per issue; a Rust build for this project needs about 10 GB.
- One branch carries one issue. Start a second branch for a second issue. When two issues are inseparable, land them together and close both from the squash commit.
- The issue body is the current spec. The thread keeps the rationale and the rejected alternatives.

## Rules

- Never commit to `main` directly.
- Never commit without the developer asking. Leave changes in the working tree so they can read `git diff`.
- Never merge a branch into `main` without the developer asking.
- Never push a branch or open a pull request.
- Never move an issue to Done before land. The `land` skill closes the issue, and the project workflow moves it to Done.
- An issue starts as a goal, scope and done-when, not a final spec. Update the issue when the plan is approved and whenever the spec changes.

## 1. Start the issue

```bash
gh issue view <number> --repo congchuahiep/giay
git switch -c <type>/<slug> origin/main
```

Types: `feat`, `fix`, `refactor`, `docs`, `chore`.

Use `.github/ISSUE_TEMPLATE/task.md` when the issue is new. The first body only needs `Goal`, `Scope` and `Done when`; the plan fills in the rest.

Move the issue to In Progress:

```bash
gh project item-edit 6 --owner congchuahiep \
  --url https://github.com/congchuahiep/giay/issues/<number> \
  --field "Status" --value "In Progress"
```

## 2. Plan before coding

Do not edit files yet. Reply with:

- The files to add, change or delete.
- The API or data shape that changes.
- The tests to add.
- What stays out of scope.

Wait for the developer to approve the plan. If the developer changes the plan, reply with the revised plan and wait again.

If the issue is too vague to plan, stop and propose a spike issue. Do the spike in the thread and record the result in the spike issue. Create the implementation issue after the spike. A spike does not land code.

## 3. Lock the spec in the issue

After the plan is approved, update the issue body with the settled goal, scope and done-when. The issue body is the durable spec; the thread keeps the rationale and the rejected alternatives. Write the body to a temporary file, then pass it to `gh issue edit`:

```bash
gh issue edit <number> --repo congchuahiep/giay --body-file <file>
```

If the plan splits the issue into two independent tasks, create a second issue and a second branch. Do not put two independent tasks in one issue or one branch.

## 4. Implement without committing

Write the code and run:

```bash
cargo fmt --all -- --check
cargo test --workspace -j 1
bun run check
```

Leave the result in the working tree. Report `git status --short` and a short `git diff --stat`, and describe the user-visible change. Do not run `git add` or `git commit`.

## 5. Review loop

The developer reviews the diff in the thread, with comments and review subthreads. Repeat step 4 until the developer says the code is good. If the review changes the spec, update the issue body before the next pass.

## 6. Commit when asked

Only after the developer says the code is good:

```bash
git add -A
git commit -m "<subject>"
```

Do not push the branch and do not open a pull request. The branch stays local.

## 7. Land with the land skill

Landing is a separate skill. Run `land` only after the developer asks to land. `land` squashes the branch into one commit on `main`, closes the issue through `Closes #<number>`, and deletes the branch.

## Example

`/github-workflow #3` for `Add the checkbox list item`.

1. Read issue #3, `git switch -c feat/checkbox origin/main`, move #3 to In Progress.
2. No file edits yet. Reply with: add `crates/plugins/list/src/checkbox.rs`, add `checked` to the list attrs, render the box in the list plugin, and add a click test. Wait for approval.
3. The developer adds keyboard toggle to the plan. Reply with the revised plan and wait again.
4. Approved. Update #3 with the settled goal, scope and done-when.
5. Write the code, run the checks, and report `git status` and `git diff --stat`. Do not commit.
6. The developer comments on the checkbox line in the diff. Fix it and report again. Repeat until the developer says the code is good.
7. The developer says to commit. Commit on `feat/checkbox`. Do not push and do not open a pull request.
8. The developer says to land. Run `land`, which squashes the branch, pushes `main`, closes #3, and deletes the branch.