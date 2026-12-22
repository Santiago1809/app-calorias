# How sôma stores AI provider keys

sôma never stores an AI API key in the SQLite database, in backups or in the
cloud. Keys live only on the device.

## Where the key lives

- **Keystore key:** a non-exportable AES-256-GCM key in Android Keystore under
  the versioned alias `com.soma.calorias.vault.aes.v1`. StrongBox is requested
  only when the device declares it (`android.hardware.strongbox_keystore`); any
  StrongBox failure falls back to a normal hardware-backed (TEE) or software key.
  There is no user-authentication or unlocked-device requirement, and no
  `androidx.security-crypto`.
- **Ciphertext file:** one file, `soma-vault.json`, inside `noBackupFilesDir`,
  which Android excludes from Auto Backup and device transfer. It is written
  atomically (temp file, `fsync`, rename) and concurrent accesses are serialized.
- **Associated data:** each blob's AAD binds the secret name and format version,
  so a blob copied from one provider entry to another fails authentication.
- **Errors:** the plugin returns typed codes (`UNAVAILABLE`, `NOT_FOUND`,
  `PERMANENTLY_UNDECRYPTABLE`, `TEMPORARY`) that never include a secret. A
  temporary failure never deletes the stored blob or the Keystore key.

## The flow

1. On first startup after the upgrade, legacy plaintext rows (`api_key`,
   `api_key_openai`, `api_key_anthropic`) are encrypted, read back and compared,
   and only then deleted. The database is scrubbed with `secure_delete`, a
   truncating WAL checkpoint and `VACUUM`; a disk-full or interrupted scrub keeps
   a non-secret marker and retries on the next start. If encryption fails the
   plaintext is kept and the next start retries. If both a vault entry and
   plaintext exist, the vault entry wins.
2. The UI stores a key through a Rust command; the Rust side calls the Android
   Keystore plugin without holding the database lock, and the plugin does the
   crypto on a background executor (not the UI thread).
3. Settings only ask `exists` (`has_api_key`). The key is decrypted only when a
   request needs it, wrapped in a Rust zeroizing type (`SecretKey`) and dropped
   after use (best effort; the HTTP adapter still copies it into its request
   state).
4. The vault plugin has no ACL grant in `capabilities/default.json`, so the
   WebView cannot invoke its commands; no Tauri command returns a stored key.
5. If the Keystore key is missing, invalidated or a blob fails authentication,
   decryption is permanently impossible: `has_api_key` is false, the app shows
   «No pude leer tu clave guardada. Escríbela de nuevo en Ajustes.», and the rest
   of the app keeps working without crashing. Saving or deleting a key always works,
   even when the vault file itself is damaged: it starts over with a new file.
6. Deleting a key removes the legacy row and the vault entry, and a deleted key
   is never resurrected by migration.

## What this protects from and what it does not

It protects against someone reading the database file, an exported `.soma`
backup, a cloud sync or an Android automatic backup, and against another app on
the same device reading the ciphertext file without the Keystore key.

It does **not** protect against:

- a rooted or otherwise compromised phone while sôma is running, because the
  decrypted key exists in app memory when a request is made and the app itself
  can decrypt it;
- the AI provider (Google, OpenAI, Anthropic), which receives the key in the
  request header;
- a malicious update signed with the project's signing key, which could ship
  code that reads or exfiltrates the key. No local encryption prevents that.
