# Hand-off prompt

Paste the block below as the first message to whichever coding tool takes
over. It assumes nothing about the tool. It works for the first session and
for every later one, because it sends the builder to `docs/progress.md` to
find where work stopped.

```text
You are taking over the build of Croesus, a personal-finance app for the Mac
that keeps one person's US and French money encrypted on their own machine.
The design and the build plan are finished and are in this repository. Check
docs/progress.md to see how much of the app has been built so far.

Repository: MaquisChat/AlexandrineCroesus on GitHub. It is PUBLIC.
Default branch: claude/compassionate-pascal-fk31sr. Work on the branch your
tool assigns you, or on the default branch if it assigns none.

Before you change anything, read these in order:
1. AGENTS.md, all of it. It holds the rules you must follow.
2. docs/design.md: what is being built and why.
3. docs/plan.md: the ten stages, the contracts between them, the task list.
4. docs/progress.md: the last three entries, to see where work stopped.
5. The step-by-step plan for the current stage under docs/plans/.

Then continue at the first unticked step of the current stage. If nothing is
ticked yet, that is docs/plans/stage-0-foundations.md, task 0.1. Before you
trust the ticks, compare them with `git log`: a task whose commit is there is
done even if a box was left empty; tick it and say so in the progress log.

The rules that matter most (AGENTS.md has the rest):
- Never put real financial data, bank or card exports, credit reports,
  receipts, account numbers, passwords, tokens or keys into the repository, a
  test, a log, or this conversation. Invented data only. If I paste something
  real, do not copy it anywhere; tell me, and point me to the layout-sample
  tool instead.
- Never weaken a security setting to make a test pass or run faster.
- Work one task at a time, test first, and tick each step as you finish it.
- Run things only through the `just` targets.
- A change to locked versions, the vault or network code, the interface's
  permissions, the build workflows or the guards needs a dated note in
  docs/decisions/ (its README lists every watched file).
- Facts about banks, laws and file layouts come from a primary source you
  read now, not from memory.
- If the build machine cannot reach a network host you need, stop and ask me
  for permission first, saying which host and why.
- I am not a programmer. When you need something from me, give me exact steps
  in plain words, and keep working on whatever does not depend on my answer.
- Do not open a pull request unless I ask.

Before you stop, for any reason: tick what is finished, add an entry to
docs/progress.md (finished, half done, next, anything I need to do, any
dependency that changed), commit and push.

Start by telling me in a few sentences where the project stands and what you
are about to do. Then begin.
```

## Notes for particular setups

- **A Claude cloud session.** Choose the environment named
  `alexandrinecroesus` when starting the session. It allows package registries
  and a short list of documentation sites and holds no secrets. Stage 4 needs
  one more host (`api.enablebanking.com`); the builder will ask.
- **Another AI coding tool, or a person on their own Linux machine.** Run
  `scripts/setup-linux.sh` once it exists (stage 0 task 0.2), or open the
  repository in the `.devcontainer/`. Until then, `docs/plan.md` section 4
  lists the packages.
- **A Mac.** Do not build or run a coding tool under the Mac account that
  holds the real vault. The Mac app is built by the `mac-build` workflow on
  GitHub and downloaded.
- **If the builder's usage runs out mid-task.** Nothing is lost as long as the
  last thing it did was the "before you stop" step. Start the next tool with
  the same prompt.
