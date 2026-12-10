---
name: land
description: >-
  Merge the current branch into main, push it, and clean up the branch, only
  when the developer has requested merging. Never loaded for review, preparation,
  passing checks, or skill installation.
metadata:
  delta-action: land
---

# Land

`/land` merges the finished branch into `main` and pushes it. It runs when the developer requests a merge, for example through Merge Change. Once it starts it does not ask again whether to merge; it stops only for the blockers below.

## Rules

- Never force push.
- Never rewrite `main` history.
- Never commit to `main` directly.
- Never pass `--no-verify` or bypass the pre-commit hook.
- Never mark an issue Done. The developer decides.
- Never delete a branch that `main` does not contain.
- Never open, close or merge a pull request.
- Never rebase, squash or force the merge when fast-forward fails.

## 1. Preflight

```bash
git fetch origin
git branch --show-current
git status --short
git diff --stat
git log --oneline main..<branch>
```

Stop and report when the current branch is `main`, or when `git log --oneline main..<branch>` prints nothing because the branch has no new commit.

## 2. Uncommitted work

The developer keeps changes in the working tree until they ask for a commit, so a dirty tree is a normal state. Stop, print `git status --short` and `git diff --stat`, and ask which files to commit. Commit only the files the developer names, with a subject in the project style (`type(scope): Subject`), and continue in the same run. Never run `git add -A`.

## 3. Check the code

```bash
cargo fmt --all -- --check
cargo test --workspace -j 1
bun run check
```

Run all three from the repository root. The repository has no CI workflow and no branch protection, so these are the required checks. They must pass on the commits being merged; a failing, pending or unrunnable check stops the merge. The pre-commit hook runs the same checks, so let it run.

## 4. Merge

```bash
git switch main
git pull --ff-only origin main
git merge --ff-only <branch>
git push origin main
```

If `git merge --ff-only` fails, stop. Report the commits `main` gained with `git log --oneline <branch>..main`, then list the files both sides changed:

```bash
git diff --name-only <branch>...main
git diff --name-only main...<branch>
```

The files in both lists are where a rebase would conflict. Suggest a resolution and wait: the developer either fixes it or asks for it. Do not rebase, force or squash.

If `git push origin main` is rejected, stop and report. Do not force push.

## 5. Clean up and verify

```bash
git rev-parse main origin/main
git merge-base --is-ancestor <branch> main
git branch -d <branch>
git rev-parse origin/<branch>
git push origin --delete <branch>
```

`git rev-parse main origin/main` must print the same commit. Delete the local branch only after `git merge-base --is-ancestor` succeeds. Delete the remote branch only when `git rev-parse origin/<branch>` prints that same merged commit; skip it when the branch was never pushed.

## 6. Report

Report the merged commit, the files it changed, and the branches that were deleted. Run `gh pr list --head <branch> --state open` and report any pull request that is still open. The issue stays In Progress until the developer moves it.