---
name: land
description: >-
  Squash the current branch into one commit on main, push it, close the issue,
  and clean up the branch, only when the developer has requested merging. Never
  loaded for review, preparation, passing checks, or skill installation.
metadata:
  delta-action: land
---

# Land

`/land` squashes the finished branch into one commit on `main`, pushes it, closes the issue through the commit message, and deletes the branch. It runs when the developer requests a merge, for example through Merge Change. Once it starts it does not ask again whether to merge; it stops only for the blockers below.

## Rules

- Run only in the local checkout. Stop when `git remote` lists `local` (a Delta copy) or when the checkout is a linked worktree. Never create or switch to another worktree.
- Never force push.
- Never rewrite `main` history. The squash adds one commit; it does not change existing commits.
- Never create any commit on `main` except the single squash commit for this run.
- Never pass `--no-verify` or bypass the pre-commit hook.
- Never change the project status directly. Closing the issue moves the project item to Done.
- Never delete a branch until the squash commit is pushed and its tree matches the branch tree.
- Never open, close or merge a pull request.
- Never rebase. Squash the branch; do not replay its commits on `main`.

## 1. Preflight

```bash
git rev-parse --show-toplevel
git remote
git worktree list
git fetch origin
git branch --show-current
git status --short
git diff --stat
git log --oneline main..<branch>
```

Stop and report when the checkout is a Delta copy (`local` remote), when the current path is a linked worktree, when the current branch is `main`, or when `git log --oneline main..<branch>` prints nothing because the branch has no new commit.

Take the issue numbers from the thread. Stop and ask when the thread names none.

## 2. Uncommitted work

The developer keeps changes in the working tree until they ask for a commit, so a dirty tree is a normal state. Stop, print `git status --short` and `git diff --stat`, and ask which files to commit. Commit only the files the developer names, with a subject in the project style (`type(scope): Subject`), and continue in the same run. Never run `git add -A`.

## 3. Check the code

```bash
cargo fmt --all -- --check
cargo test --workspace -j 1
bun run check
```

Run all three from the repository root. The repository has no CI workflow and no branch protection, so these are the required checks. They must pass on the commits being merged; a failing, pending or unrunnable check stops the merge. The pre-commit hook runs the same checks, so let it run.

## 4. Squash and push

```bash
git switch main
git pull --ff-only origin main
git merge-base --is-ancestor main <branch>
git merge --squash <branch>
git commit -m "<subject>" -m "<body>" -m "Closes #<issue>"
squash=$(git rev-parse HEAD)
git push origin main
```

`git merge-base --is-ancestor main <branch>` must succeed. When it fails, `main` gained commits the branch does not contain; stop and report them with `git log --oneline <branch>..main`. Do not rebase, merge or force the branch.

When `git merge --squash` conflicts, stop and report the conflicts. Suggest a resolution and wait; do not resolve automatically.

Build the message from `git log --reverse --format=%s main..<branch>`. When the branch has one commit, reuse its full message. When it has several, use the first subject as the subject and list the remaining subjects in the body. Append `Closes #<issue>`, or every number for several issues: `Closes #4, #5`.

The pre-commit hook runs on the squash commit. If the commit fails, stop and report; leave the branch and the staged changes in place. Do not delete anything.

If `git push origin main` is rejected, stop and report. Do not force push.

## 5. Close and verify the issue

The `Closes` keyword closes the issue when the squash commit reaches `main`. Wait a few seconds, then check each issue:

```bash
gh issue view <issue> --repo congchuahiep/giay --json state,projectItems
```

The issue must be `CLOSED` and the Giấy Roadmap status must be `Done`. When the issue is still open or the status is not `Done`, report it and stop. The squash commit is already on `main`; do not run `land` again. Do not run `gh issue close` or `gh project item-edit`.

## 6. Clean up

```bash
git diff --quiet <branch> "$squash"
git branch -D <branch>
```

`git diff --quiet` must succeed, because the squash commit's tree must match the branch's tree. When it fails, the squash commit is already on `main`; report it and leave the branch. Do not run `land` again. Delete the local branch only after that check. Delete the remote branch only when `git rev-parse --verify --quiet origin/<branch>` finds it and `git diff --quiet origin/<branch> "$squash"` succeeds; skip it when the branch was never pushed.

## 7. Report

Report the squash commit, the issue and project status, the branches that were deleted, and the files the commit changed with `git show --stat "$squash"`. Run `gh pr list --head <branch> --state open` and report any pull request that is still open.