# Start here

Unzip the kit into the root of the ytcut repository, commit it, open your coding agent there, and paste the prompt below. It makes the agent work through all of `PROMPTS.md`.

If you would rather check each step yourself, ignore this file and paste the prompts from `PROMPTS.md` one at a time.

````text
Finish ytcut. Everything you need is in this repository:

- AGENTS.md: rules, architecture, interface specification. It applies to every task.
- PROMPTS.md: twelve tasks, each in its own block.
- design/: every screen as .png, .txt and .ans. Read design/README.md first. These are the target, not a suggestion.
- assets/logo/: the logo.
- docs/: the website with a playable preview of the intended behaviour.

Before you change anything, read all of AGENTS.md, PROMPTS.md and design/README.md, and look at every .png in design/. Then work in this way.

Order
1. Create the branch `next` from main. Do tasks 1 to 12 in order, including task 6. Commit in small steps.
2. Keep PROGRESS.md up to date: for each task its state, the commands you ran with their real results, decisions you made, and what could not be tested. After an interruption or a context reset, read PROGRESS.md and `git log` first and continue from there.
3. Start every task with fresh context if your tool allows it, for example a new session or a subagent that gets AGENTS.md and the one task. Reread the task before you call it done, and go through its "Done when" list item by item.
4. Do not begin a task while a check from an earlier one fails. If you are stuck on the same problem after three honest attempts, write down what you tried, choose the simplest solution that meets the specification, and go on. Never weaken a test, hide an error or fake a result to get past a check.

Working without me
5. Do not wait for me between tasks. Where a task says to show me something or to ask, decide yourself by the priorities in AGENTS.md and record the decision in PROGRESS.md. In particular:
   - Task 1: fix the release process, but do not create a release or a tag. There is one release at the end.
   - Task 7, item 16: if the player link needs more than 500 lines, write the plan into PROGRESS.md, look for a simpler one once, then build it.
   - Task 11: fix every finding that a user would notice. Keep the rest in INSPECTION.md instead of deleting it.
   - Task 12: prepare the files, do not submit anything.
6. The "You check" lines are for a person. Do them yourself as far as you can, by driving the real program in tmux, and note which ones still need human eyes or ears.
7. For each screen in design/, compare the running program with the .txt and .png at the same size. Songs, times and waveforms may differ. Layout, wording, spacing and colours may not.

Never
8. Never push to main, create tags or releases, publish to crates.io, change repository settings, or open pull requests. Never read my browser cookies or touch my real music folder or ytcut settings.

At the end
9. Set the version to 0.5.0 and write its changelog entry, so that scripts/release.sh is ready to run. Where a task says v0.4.5, use 0.5.0.
10. Run all checks from AGENTS.md once more from a clean clone of the branch.
11. Write HANDOVER.md for me, two pages at most: what works now; what you could not test; then everything only I can do, as numbered steps in the right order with exact commands and links. That includes pushing the branch and merging it, the release, the first publish to crates.io, trusted publishing, the `release` environment on GitHub, switching GitHub Pages to Actions, and nixpkgs.

Start now with task 1.
````

## What stays with you

An agent cannot or should not do these. `HANDOVER.md` will list the exact steps.

1. Try the program with real songs, real speakers and a real YouTube link.
2. Merge the branch and run the release.
3. Publish the first version on crates.io with your account, then switch on trusted publishing.
4. In the repository settings, change Pages to "GitHub Actions".
5. Submit to nixpkgs yourself, in your own words, once other people use ytcut.
