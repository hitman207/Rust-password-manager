# Vault

A small, local, pure-Rust desktop password manager. There is no account, no
cloud, and no network access: everything lives in one encrypted file on your
own machine.

## Run

```bash
cd vault
cargo run
```

On first launch you'll be asked to create a master password. On later launches,
enter it to unlock. Build a standalone binary with `cargo build --release`
(`target/release/vault.exe` on Windows).

## Where the vault is stored

`dirs::config_dir()/vault/vault.vlt` — on Windows this is usually
`C:\Users\<you>\AppData\Roaming\vault\vault.vlt`.

Keep a backup of that file somewhere you trust. If you lose the master
password, the vault cannot be recovered.

## Security model

- **Key derivation:** Argon2id, 64 MiB memory cost, 3 passes, 4 lanes, with a
  fresh 16-byte random salt. The master password is never stored after the key
  is derived.
- **Encryption:** XChaCha20-Poly1305 authenticated encryption with a fresh
  24-byte random nonce on every save. Any tampering with the file is detected
  and reported as a failed unlock.
- **In memory:** the derived key is held in a `zeroize`-backed container and
  wiped when the vault is locked. Entries are decrypted only while unlocked.
- **Auto-lock:** the vault locks itself after 5 minutes of inactivity. You can
  also lock manually at any time. The app always starts locked.
- **Clipboard:** copied passwords are cleared from the clipboard after about
  15 seconds.
- **Writes:** the vault file is written to a temporary sibling and then renamed
  into place, so a crash mid-save does not corrupt it.
- **No network:** the app makes no network calls and sends no telemetry.

## What it does

- Create/unlock/change the master password
- Add, edit, search, and delete entries (title, username, password, URL, notes)
- Reveal a password temporarily, copy it, or generate a strong one
- Auto-lock on idle
- Home button clears search, leaves the entry detail, and returns to the list;
  with nothing selected, a Home view shows the entry count and a "+ New entry"
  button
- Close button leaves the entry detail without deleting the entry, saving any
  unsaved edits automatically

## Non-goals

No cloud sync, no accounts, no browser extension or autofill, no mobile app,
and no export of plaintext passwords. This is a single-user, single-device
vault.

## Tests

```bash
cd vault
cargo test
```

The tests cover encryption round-trips, tamper detection, wrong passwords,
atomic storage, master-password changes, password generation rules, and
session locking. They use temporary directories and never touch your real
vault.
