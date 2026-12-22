# Cifrado de extremo a extremo para la nube opcional (S32)

Módulo: `crates/calorias-core/src/cloud_crypto.rs`. Núcleo puro, sin UI ni red; la UI y el
cliente de sincronización lo consumen. Implementa el cifrado E2E decidido en S32: el servidor
solo ve texto cifrado y metadatos mínimos.

## Esquema

1. **Frase de recuperación**: 24 palabras en inglés (BIP-39, entropía de 256 bits desde el
   CSPRNG del sistema operativo). Se valida y normaliza lo que escribe el usuario: NFKD,
   minúsculas, espacios colapsados; solo se aceptan exactamente 24 palabras, palabras conocidas
   y suma de verificación válida. Los errores son tipados y nunca incluyen la frase.
2. **Derivación de clave maestra** (`derive_master_key`):
   - Semilla: `to_seed("")` de BIP-39 (PBKDF2-HMAC-SHA512, 2048 iteraciones, contraseña vacía).
   - Argon2id v1.3: `m = 65 536 KiB` (64 MiB), `t = 3`, `p = 1`, salida de 32 bytes.
   - Sal de Argon2: `"soma/cloud/v1"` (13 bytes fijos) || sal aleatoria de 16 bytes por cuenta
     (`generate_account_salt`, generada en el dispositivo; no es secreta y se guarda con la
     cuenta).
   - La salida es la **clave maestra** (32 bytes).
3. **Separación de subclaves** (`MasterKey::data_key`, `MasterKey::auth_binding_key`,
   `MasterKey::record_id_key`):
   HKDF-SHA256 con `ikm = clave maestra`, `salt = sal de 16 bytes de la cuenta`,
   `info = "soma/cloud/v1/data"`, `"soma/cloud/v1/auth-binding"` o
   `"soma/cloud/v1/record-id"`, salida de 32 bytes.
   `DataKey`, `AuthBindingKey` y `RecordIdKey` son tipos distintos: una clave nunca se usa para
   dos propósitos. `RecordIdKey::record_id(kind, local_id)` calcula
   `HMAC-SHA256(kind || 0x00 || local_id)` en hexadecimal (S41): el servidor solo ve un id opaco.
4. **Sobre cifrado** (`encrypt_record` / `decrypt_record`):
   - AEAD XChaCha20-Poly1305 con una nonce aleatoria nueva de 24 bytes por mensaje (CSPRNG).
   - Datos asociados (AAD): `record_id || ":" || schema_version || ":" || user_id` (decimal).
     Así un texto cifrado no se puede mover a otro registro, versión de esquema ni usuario.
     `record_id` y `user_id` deben ser no vacíos y sin `:` para que el AAD no sea ambiguo; la
     función los rechaza con `InvalidContext`.
   - Sobre serializado como JSON compacto:
     `{"v":1,"alg":"xchacha20poly1305","nonce":"<base64url sin relleno>","ct":"<base64url sin relleno>"}`
     donde `ct` es el texto cifrado con la etiqueta Poly1305 de 16 bytes al final.
   - `v` es la versión del formato del sobre (hoy 1). `schema_version` es la versión del
     registro que el llamador pasa a `encrypt_record`/`decrypt_record` y viaja autenticada en el
     AAD, no dentro del JSON.

## Errores tipados

- Frase: `InvalidWordCount(n)`, `UnknownWord(i)`, `InvalidChecksum`, `InvalidPhrase`.
- Contexto: `InvalidContext`, `Rng`, `Derivation`.
- Sobre: `Malformed(motivo)`, `UnsupportedVersion(v)`, `UnsupportedAlgorithm`,
  `AuthenticationFailed`.

`AuthenticationFailed` cubre **a la vez** clave incorrecta y datos manipulados: XChaCha20-
Poly1305 no permite distinguirlos y devolver variantes distintas crearía un oráculo. Los
errores nunca contienen texto plano, claves ni la frase.

## Higiene de secretos

- `MasterKey`, `DataKey`, `AuthBindingKey`, `RecordIdKey` y `RecoveryPhrase` se borran con `Zeroize` al
  destruirse (`ZeroizeOnDrop`); la semilla y las salidas intermedias usan `Zeroizing`.
  La limpieza en memoria es de mejor esfuerzo: el sistema operativo, el asignador o una
  volcada de memoria/swap pueden conservar copias.
- Los tipos de clave no implementan `Debug`, `Display`, `Serialize` ni `Clone` (probado con
  doctests `compile_fail`). La frase expone su texto solo con `RecoveryPhrase::as_str()` para
  mostrarla al usuario como respaldo.
- Sin `unsafe`, sin registro (logging) y sin comparaciones de secretos fuera de tiempo
  constante (`ct_eq` con `subtle`; la verificación de la etiqueta AEAD es interna).
- Aleatoriedad solo de `getrandom` (CSPRNG del sistema operativo).

## Parámetros y rendimiento

- Presupuesto de memoria en Android de gama baja: 64 MiB para Argon2id, una sola vez al
  desbloquear la nube (la clave derivada se mantiene en memoria mientras la sesión lo requiera;
  el diseño de la UI/almacenamiento de esa clave es de T62).
- Prueba de tiempo en `kdf_timing_budget`: mide una derivación con los parámetros de producción
  y falla si supera el presupuesto documentado de 30 s en perfil debug. Medido en este PC:
  ≈ 8.5 s en debug sin optimizar y ≈ 259 ms en release optimizado. **El costo en teléfono real
  no está medido** y debe verificarse en un dispositivo de gama baja antes de fijar la UX (por
  ejemplo, mostrar progreso o usar un hilo de trabajo).
- Nonces aleatorias de 24 bytes: colisión despreciable; 10 000 cifrados en prueba no repiten
  nonce ni sobre.

## Modelo de amenaza

Protege contra:

- Un servidor o administrador de base de datos comprometido o curioso (incluido el propietario
  de la instancia alojada) que lea los registros sincronizados.
- Fuga de copias de seguridad del servidor o de su base de datos.
- Manipulación de registros en tránsito o en reposo: cualquier cambio en `ct`, `nonce`,
  `v`, `alg`, `record_id`, `schema_version` o `user_id` se detecta al descifrar.
- Intercambio de un texto cifrado entre registros o entre usuarios (AAD).

No protege contra:

- **Metadatos**: identificadores de registro, versiones (`v` del sobre, `schema_version`),
  tombstones, fechas/horas de creación y modificación, tamaños de los sobres, dispositivo, y el
  correo de la cuenta. El servidor los ve y los RLS no los ocultan al administrador.
- Pérdida de la frase de recuperación: sin ella no hay forma de recuperar los datos en la nube
  (el usuario lo acepta explícitamente, S32). Nadie en el servidor puede recuperarla.
- Dispositivo comprometido: malware o un atacante con acceso a la memoria o a la pantalla
  durante el uso ve la frase o las claves derivadas. `Zeroize` es de mejor esfuerzo.
- Ataques de canal lateral físicos o de microarquitectura, ni fuerza bruta offline contra la
  frase: si la frase se elige débilmente (las frases generadas por la app tienen 256 bits de
  entropía), Argon2id solo ralentiza el ataque.
- La clave de API de IA y las fotos quedan fuera de la nube (S32); no las toca
  este módulo.

## Dependencias y licencias

Directas (todas permisivas; `bip39` es CC0-1.0, dominio público):
`bip39` 2.2.2 (CC0-1.0), `argon2` 0.5.3 (MIT OR Apache-2.0), `chacha20poly1305` 0.10.1
(Apache-2.0 OR MIT), `hkdf` 0.12.4 (MIT OR Apache-2.0), `sha2` 0.10.9 (MIT OR Apache-2.0), `base64` 0.23.1 (MIT OR Apache-2.0),
`getrandom` 0.2.17 (MIT OR Apache-2.0), `zeroize` 1.9.2 (Apache-2.0 OR MIT), `subtle` 2.6.1 (BSD-3-Clause),
`unicode-normalization` 0.1.26 (MIT OR Apache-2.0 AND Unicode-3.0).
