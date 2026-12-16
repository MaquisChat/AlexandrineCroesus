# The Linux build machine as a container

`devcontainer.json` describes a ready-made Linux machine for building and
testing Croesus: Ubuntu 24.04, Rust 1.97.0, Node 22 and pnpm 10.28.0, then
`scripts/setup-linux.sh` and `just setup`.

Opening it downloads a base image from Microsoft's container registry
(`mcr.microsoft.com`) and two "features" from GitHub's (`ghcr.io`).

**Status:** confirmed on 2026-12-16. The hand-started workflow `devcontainer`
(`.github/workflows/devcontainer.yml`) built this container on a fresh GitHub
machine and ran `just ci` inside it, green. The base image and both features
are now pinned to the digests that run used (base image index
`sha256:d94c97dd…`, rust feature 1.6.1, node feature 2.1.2; full digests in
`devcontainer.json` and `docs/decisions/0008-ci-workflow.md`). To move to
newer ones, change the digests, start the workflow by hand, and record the
result in a decision note.

To use it: open the repository in an editor that supports development
containers (for example VS Code with the Dev Containers extension), choose
"Reopen in Container", then run `just ci` in its terminal.

Never open a real vault inside this container. It is a build machine and only
ever sees invented data.
