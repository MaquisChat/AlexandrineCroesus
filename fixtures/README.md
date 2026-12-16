# Fixtures

Everything in this folder is invented. No file here came from a real bank, card issuer, shop, credit bureau or person.

- `croesus-fixturegen` writes every file here from a fixed seed (`just fixtures`), except the vault in the last point. Do not edit a file by hand: `just fixtures-check` regenerates the folder and fails on any difference.
- `manifest.json` lists every file with its SHA-256 and where it came from.
- People, banks and merchants come from made-up name tables. Any resemblance to a real person or business is a coincidence.
- Account numbers are harmless on purpose: every IBAN starts `FR00`, check digits no real IBAN can have (they run from 02 to 98); the US routing number is always `000000000` and the account numbers behind it are random digits; card endings run only from `0000` to `0009`.
- Strings that start `CANARY-` are markers. Tests search disks, logs and error messages for them to prove that nothing leaks in plain form.
- `vault-v1/` and `vault-v1.recovery-key.txt` are an invented vault in format 1, made once on Linux on 2026-12-16 with `croesus-fixturegen vault-fixture`. Its passphrase is `invented fixture passphrase only`. A vault cannot be made twice with the same bytes, so it is never regenerated: `manifest.json` lists its files by the hash of the bytes on disk, and `crates/core/tests/vault_fixture.rs` proves that it opens.
