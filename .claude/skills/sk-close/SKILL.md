---
name: sk-close
description: Close a piece of work on Skraft once it is merged or given up — check what really landed, put what was learned where it lasts (design page, decision record, CLAUDE.md, skill, memory), note what is left, write the journal entry, then clear the worktree away. Use when the user says a piece of work, a branch or a feature is finished and asks to close it, wrap it up or tidy up after it (not to merge it, nor to write a release's changelog — that is /sk-changelog).
argument-hint: "[<branch or worktree name>] [--dropped]"
---

# Closing a piece of work

A merge keeps the code. What goes with the conversation is the rest: why this way, what was
tried and failed, what is still to do. This skill keeps that part while it is fresh, each thing
once and in the place where it will be read again.

It neither merges nor commits nor pushes by itself, and it fixes nothing: what it finds missing
is reported, and done on the user's word.

## Steps

1. **Which work.** The argument (`crossings`, `feature/crossings`), else the current branch, else
   the one this conversation was about. On `main` with several candidates, ask. `--dropped`: work
   given up, never merged.

2. **What really happened**, from git, not from memory:

   - The merge: `git log --merges --first-parent -1 --format='%h %cs %s' --fixed-strings
     --grep="/<name>'" main` (`feature/` or `fix/`; the branch may be gone already; a work of
     several merges has several). Its commits: `git log --format='%h %s%n%b' <merge>^1..<merge>^2`,
     its files: `git diff --stat <merge>^1 <merge>`.
   - Pushed or not: `git fetch origin main`, then
     `git merge-base --is-ancestor <merge> origin/main`.
   - The worktree `../skraft-<name>`: there or not, clean or not (`git -C … status --short`).

   Not merged and no `--dropped`: say what is missing (changes not committed, commits not on
   `main`) and stop. Closing comes after the merge.

3. **What the branch owed**, by the rules of `CLAUDE.md`. Look at the diff, list only what is
   missing:

   - a change of design without its page in `docs/`, a structuring choice without its record in
     `docs/decisions/`;
   - a feature without its page, scenario and images in `guide/fr/`;
   - a GitHub issue the commits or the conversation name, with no answer (`gh issue view <n>
     --comments`). Draft the answer; send or close nothing without the user's yes.

   The other languages and the changelog wait for the tag: not missing.

4. **What was learned.** Go through the conversation for what the diff does not say: a wrong lead
   and what ruled it out, a surprise of the kernel, of the GPU or of a platform, a correction the
   user made, a way of testing that worked. For each, one place, the first that fits:

   | What | Where |
   |---|---|
   | Why the design is so, an alternative ruled out | its page's *Why*, or a decision record |
   | A trap at one place of the code | a comment there |
   | A rule for every contributor | `CLAUDE.md` |
   | A procedure done several times | a skill `sk-<name>`, or a script in `scripts/` |
   | A preference of the user, a trap of this machine | the agent's memory |
   | Nobody will need it again | nowhere |

   Most work teaches one or two things, often none: say so rather than fill the table. A lesson
   already written is made sharper where it is, not written twice. A lesson the agent's memory
   already holds and that served again is offered for `CLAUDE.md`, a skill or a page, and its
   memory then removed.

   Changes to files of the repository are **proposed**, in one list, each with its text; on the
   user's yes they go in a branch of their own.

5. **What is left.** Each remaining point, with what it waits for: a decision, a tester, a
   version. When `docs/REVIEW.md` exists (it is private, not every contributor has it), offer to
   add them there and to tick what the work settled; write there only on the user's yes. Without
   it, offer a GitHub issue.

6. **The agent's memory**, when this session has one (a memory folder named in its instructions;
   else skip this step and give the journal entry in the answer). Written without asking:

   - the work's own file: what was done, the merge, what is left. Correct what went stale
     ("not merged", "not pushed", "next: …"), don't add a line that contradicts it;
   - its index line: nothing left, moved to the archive index if there is one, else removed;
     something left, the subject and what it waits for, under 150 characters, with no hash nor
     date;
   - `journal.md`, the newest entry first (made at the first closing, with its line in the
     index). Four lines at most, a line with nothing to say left out:

     ```markdown
     ## 2026-12-24 — Crossings counted as points (`92c4a4bd`)
     - **Problem:** a locked line ran past the crossings it should stop on.
     - **Decision:** every crossing is a point, for every tool that snaps.
     - **Dead end:** …, because ….
     - **Left:** …
     ```

     It is for the user as much as for the agent: in the user's language, readable without the
     conversation. A work given up is entered too, its reason first: that is the entry that saves
     the most time later.

   Only what is known: a reason not found in the conversation, the commits or the pages is asked
   or left out, never guessed.

7. **Clear away.** When the worktree is still there, clean and merged, and the user agrees (it
   may be another session's): `scripts/drop-worktree.sh <name>`, alone, never chained after
   another command. It refuses changes not committed, a branch not merged or a program still
   running: report the refusal, don't force it. `--unmerged` only for a work given up, after
   showing the commits that will be lost (`git log --oneline main..<branch>`) and on an explicit
   yes.

8. **Report**, in the user's language, short: what is closed, what was written and where, what is
   left and for whom. Then, in one question, what waits for a yes: the changes proposed to the
   repository, the additions to `docs/REVIEW.md`, the issue's answer, the push, the worktree.
