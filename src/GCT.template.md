# GCT.md: committing with gct

`gct` is a terminal tool that stages and commits with a chosen author date and time. It can also push. Use it only when the user asks you to commit. Do not commit on your own initiative.

## Before you commit

1. Run `git status`.
2. `gct` runs `git add .`, which stages everything under the current directory. Look for unrelated, generated or untracked files first.
3. Never commit secrets: `.env` files, keys, tokens, credentials.
4. If `git status` shows files the user did not expect, stop and ask.

## Command form

```
gct -d YYYY-MM-DD -t HH:MM:SS -b <branch> -m "<type>: <one-line summary>" -ml "- <item> - <item>" [--push]
```

Passing any of `-d`, `-t`, `-b`, `-m`, `-ml` or `--push` skips the TUI and commits straight away.

| Flag | Meaning | Default |
| --- | --- | --- |
| `-d` | Commit date `YYYY-MM-DD` (`YYYY:MM:DD` is also accepted) | today |
| `-t` | Commit time `HH:MM:SS`, 24h | now |
| `-b` | Branch to push to | current branch |
| `-m` | One-line commit message. Required. | none |
| `-ml` | Description. Each item becomes a bullet. | none |
| `--push` | Push to `origin/<branch>` after committing | local commit only |

Other flags, not for committing: `--agent` prints the usage guide. `--account` opens the saved-accounts TUI. `--clear-config` deletes the saved configuration. Do not run `--account` or `--clear-config` unless the user asks.

Amend and dry run exist only in the TUI. There is no `--amend` or `--dry-run` flag. The flag-based commit never amends.

Without a terminal and without a commit flag, `gct` exits with `gct needs an interactive terminal; run it directly in a shell`. Always pass flags.

## Quoting rules

- Quote the `-m` and `-ml` values.
- In `-ml`, separate items with ` - ` (space, dash, space). An item may then contain flags such as `-d` or `--agent`, and words like `log-in`.
- Or put one item per line.
- The short form `-ml "-one -two"` also works, but it splits at every ` -`. Avoid it when items mention flags.

Example:

```
gct -d 2026-05-05 -t 15:45:15 -b main -m "feat: add auth" -ml "- integrate login - integrate register"
```

This produces the message:

```
feat: add auth

- integrate login
- integrate register
```

## Exit codes and failures

Errors print to stderr as `Error: <reason>` and exit with code 1. Success prints one line and exits 0. Ctrl+C prints `Cancelled.` and exits 130.

| Situation | Message |
| --- | --- |
| Not in a git repo | `Error: Not a git repository: ...` |
| Detached HEAD | `Error: HEAD is detached; check out a branch before committing` |
| No `-m` | `Error: -m <message> is required (run `gct --agent` for the format)` |
| Bad date | `Error: Please set a valid date` |
| Bad time | `Error: Please set a valid time (HH:MM:SS)` |
| Empty branch | `Error: Please choose a branch` |
| Invalid branch name | `Error: ` followed by the branch problem text |
| Empty message | `Error: Please write a commit message` |
| Staging fails | `Error: Staging all files failed: ...` |
| Login check fails with `--push` (active saved account) | `Error: Not committed: ...` (checked before committing) |
| Push fails | `Error: Committed locally, but push failed: ...` (the commit exists; do not recommit) |
| No terminal and no commit flag | `Error: gct needs an interactive terminal; run it directly in a shell` |

Success lines:

- `Done. commit (<date> <time>) -> local only (add --push to push)`
- `Done. commit (<date> <time>) -> push origin/<branch>`

## Commit message convention (project suggestion, not a gct rule)

- Subject: short, conventional, `type: summary`, for example `feat: add auth` or `fix: handle empty branch`.
- Then bullets, one per change, via `-ml`.

## What not to do

- Never use `--push` unless the user said to push.
- Never amend or force push unless the user asked. `gct` has no amend flag. Do it only if the user asks, with plain git.
- Never commit when `git status` shows files the user did not expect.
- Never commit secrets.
- Do not invent a date or time. Use the ones the user gave, or omit `-d` and `-t` for now.

## How to check

- Run `gct --agent` to print the same format from the tool itself.
- After a commit, run `git log -1` to confirm the message, author date and branch.
