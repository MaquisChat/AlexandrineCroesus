#!/usr/bin/env bash
# The interface's half of `just audit` (note 0006): known vulnerabilities in the packages locked in
# ui/pnpm-lock.yaml (pnpm asks the npm registry), and the licence of every package installed for
# the interface, checked against the list below. Changing this file needs a note in docs/decisions/.
set -euo pipefail
export LC_ALL=C
allowed='MIT|MIT-0|Apache-2.0|Apache-2.0 OR MIT|MIT OR Apache-2.0|BSD-2-Clause|BSD-3-Clause|ISC|MPL-2.0|BlueOak-1.0.0|CC0-1.0'
pnpm --dir ui audit
pnpm --dir ui licenses list --json | node -e '
  const allowed = new RegExp("^(" + process.argv[1] + ")$");
  let text = "";
  process.stdin.on("data", (d) => (text += d)).on("end", () => {
    let list;
    try { list = JSON.parse(text); } catch { console.error("audit-ui: pnpm gave no licence list"); process.exit(1); }
    let seen = 0, bad = 0;
    for (const [licence, packages] of Object.entries(list)) {
      seen += packages.length;
      if (!allowed.test(licence)) {
        bad += 1;
        console.error(`audit-ui: licence "${licence}" is not on the list: ${packages.map((p) => p.name).join(", ")}`);
      }
    }
    if (seen === 0) { console.error("audit-ui: pnpm listed no packages; run just setup"); process.exit(1); }
    process.exit(bad ? 1 : 0);
  });
' "$allowed"
