# The Linux build machine as a container

`devcontainer.json` describes a ready-made Linux machine for building and
testing Croesus: Ubuntu 24.04, Rust 1.97.0, Node 22 and pnpm 10.28.0, then
`scripts/setup-linux.sh` and `just setup`.

Opening it downloads a base image from Microsoft's container registry
(`mcr.microsoft.com`) and two "features" from GitHub's (`ghcr.io`).

**Status:** checked by the hand-started workflow `devcontainer` (see
`.github/workflows/devcontainer.yml` and `docs/decisions/`). Until that
workflow has run green, treat this file as unconfirmed.

To use it: open the repository in an editor that supports development
containers (for example VS Code with the Dev Containers extension), choose
"Reopen in Container", then run `just ci` in its terminal.

Never open a real vault inside this container. It is a build machine and only
ever sees invented data.
