# Croesus

A single-user Mac app for one person's money in the United States and France.
Everything is stored encrypted on the owner's own machine.

**Status:** stage 0 (foundations) is built: the checks run on every push, and
an empty app window builds and opens on GitHub's Mac machines. A downloaded
build would not open on the owner's Mac, so the owner builds the app on that
Mac instead ([docs/build-on-my-mac.md](docs/build-on-my-mac.md)); stage 0
closes when that build opens. Stage 1 (the encrypted vault and a
command-line tool over it) is built and has been through its security
review. Nothing holds money yet, and there is nothing to see in the window
until stage 3.
`docs/progress.md` has the latest.

## Where to start

| Read | For |
|---|---|
| [AGENTS.md](AGENTS.md) | The working rules for any coding tool or person building this |
| [docs/design.md](docs/design.md) | What is being built, why, and in what stages |
| [docs/plan.md](docs/plan.md) | The build plan: ten stages, the contracts between them, every task |
| docs/plans/ | Step-by-step plans for stages 0 to 2; later stages get theirs before their code |
| [docs/progress.md](docs/progress.md) | The log of what was done and what is next |
| [docs/handoff-prompt.md](docs/handoff-prompt.md) | The message to paste into a coding tool to start or continue the build |
| [docs/build-on-my-mac.md](docs/build-on-my-mac.md) | The owner's steps to build and install the app on their own Mac |
| [docs/owner-answers.md](docs/owner-answers.md) | Questions only the owner can answer |
| [docs/decisions/](docs/decisions/) | Dated notes on choices made along the way |
| [docs/research/](docs/research/) | The research the design rests on, with confidence marks |

## The one rule that matters most

Never put real financial data, real bank exports, real credit reports or real
keys into this repository, a cloud session, a test file, a prompt or a log.
This repository is public. The design explains the safe ways to work
(section 9.9).
