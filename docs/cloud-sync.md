# Motor y servidor de sincronización opcional (S41)

Módulo Rust: `crates/calorias-core/src/cloud_sync/` (motor, transporte y tipos) y
`crates/calorias-core/src/cloud_sync.rs` (API pública).
Esquema: `supabase/migrations/20261222000000_cloud_sync.sql`.
Este documento cubre el **motor de sincronización** y el **esquema del servidor**. No incluye
UI, inicio de sesión ni comandos Tauri: el texto de la tarea siguiente los añade. El motor recibe
`user_id`, un token de acceso y una `MasterKey` derivada de la frase de 24 palabras; el método de
inicio de sesión (correo+contraseña, magic link, etc.) todavía no está decidido.

## Registros sincronizados

Un registro es una unidad inmutable en su identidad, versionada por `edited_at_ms` y `device_id`:

| Tipo (`kind`) | `local_id` | Dato (`data`) | Origen local |
| --- | --- | --- | --- |
| `meal` | `meals.backup_id` | `BackupMeal` sin foto (`photo: null`) | `meals` + `meal_items` |
| `measurement` | fecha `YYYY-MM-DD` | `Measurement` | `measurements` |
| `custom_product` | código de barras | `BackupCustomProduct` | `custom_products` |
| `exercise_log` | `fecha|día|nombre_normalizado` | `ExerciseLog` | `exercise_logs` |
| `goal` | fecha `YYYY-MM-DD` | `GoalEntry` | `goal_history` |
| `profile` | `"profile"` | `Profile` | `settings['profile']` |
| `routine` | `"routine"` | `RoutineRecord` normalizado | `settings['routine']` |
| `setting` | clave permitida | valor de texto | `settings` (solo lista permitida) |

La lista permitida de ajustes es exactamente `backup::SETTINGS_ALLOWLIST`
(`goal_kcal`, `adaptive`, `web_research`, `provider`, `model`, `model_openai`,
`model_anthropic`, `stt.model`). Las claves de API de IA (`api_key*`), cualquier ajuste
desconocido y todo lo relacionado con la cuenta o la sincronización nunca se leen como registro
ni se envían. Las fotos de comida **no** se sincronizan.

La validación y normalización reutilizan las reglas de `backup.rs`: fecha, comida, alimento,
medición, meta, producto propio, registro de ejercicio, perfil, rutina y ajustes. Un registro
remoto inválido (sobre mal formado, cifrado movido a otro id o usuario, valores absurdos, clave de
ajuste fuera de la lista, versión de esquema desconocida) se **salta y se reporta**; nunca
interrumpe los demás ni se convierte en un borrado local.

## Identificador opaco y sobre cifrado

- Clave de identificador: `MasterKey::record_id_key()`, derivada por HKDF-SHA256 con
  `info = "soma/cloud/v1/record-id"`, independiente de `data_key` y `auth_binding_key`.
- `record_id = HMAC-SHA256(record_id_key, kind || 0x00 || local_id)` en hexadecimal minúscula de
  64 caracteres. El servidor no ve el tipo, la fecha, el código de barras ni el id local.
- El texto plano es el JSON compacto `{"kind":"…","local_id":"…","data":…}` cifrado con
  XChaCha20-Poly1305 (`cloud_crypto::encrypt_record`). El AAD es
  `record_id:schema_version:user_id` (ya implementado en `cloud_crypto`), así que un sobre no se
  puede mover a otro registro, versión o usuario. Al descifrar se comprueba además que
  `HMAC(kind, local_id) == record_id` y que el `local_id` coincide con los datos.
- `schema_version` actual del motor: `1`.
- `key_check`: sobre cifrado con `data_key` sobre `soma/cloud/v1/key-check`, con record id
  `"key-check"` y el mismo AAD. La cuenta guarda `kdf_salt` (16 bytes) y `key_check`; un segundo
  teléfono comprueba la frase antes de sincronizar. Si la sal no coincide devuelve error de sal;
  si el sobre no autentica, `WrongRecoveryPhrase`.
- Las lápidas (`deleted = true`) no llevan sobre: el servidor guarda `payload = null`. Un
  dispositivo las aplica si conoce su `record_id` en `sync_state`; un teléfono nuevo ignora
  lápidas desconocidas y nunca crea lápidas por registros ausentes.

## Estado local y detección de cambios

`MealLog::open` crea de forma idempotente (sin tocar tablas existentes):

- `sync_state(kind, local_id, record_id, fingerprint, seq, edited_at_ms, device_id, pending,
  deleted, schema_version)`, clave primaria `(kind, local_id)` y `record_id` único.
- `sync_meta(key, value)` con `cursor`, `device_id` y `account`.

`scan` no usa red: lee el estado local válido (comidas, mediciones, metas, ejercicios, productos,
perfil, rutina y ajustes permitidos), calcula una huella SHA-256 del JSON canónico del registro y
la compara con `sync_state`. Marca altas, ediciones y, para registros antes sincronizados que
desaparecen, lápidas. Diferencias puramente de representación no cuentan: los números se
normalizan (`-0.0` → `0.0`) y el JSON se reconstruye desde tipos; los cambios de foto o de
ruta de foto no forman parte de la huella. Un registro local inválido se reporta y no provoca
borrado. El coste medido en prueba con 2 000 comidas es de cientos de ms en debug para la primera
pasada (escritura de estado) y ~unos cientos de ms en pasadas sin cambios.

## Fusión y sincronización

- Decisión pura `merge::decide_merge(local, remote, now_ms)`: gana la marca más reciente
  `(edited_at_ms, device_id)`; es simétrica en ambos dispositivos e incluye lápidas. Las marcas
  futuras se limitan a `now + 5 min` (y el servidor aplica el mismo límite al guardar), de modo
  que un reloj erróneo no gana para siempre.
- Al vincular por primera vez un dispositivo con datos locales **nunca sincronizados**
  (`seq` ausente), gana la nube en el conflicto; los registros nuevos de cada lado se unen.
  Un teléfono vacío no crea lápidas ni sobrescribe datos de la nube con valores por defecto.
- `sync_once` hace: `scan`, trae todas las páginas (`pull_records` con cursor), aplica cada página
  en **una transacción SQLite que incluye el cursor**, empuja los pendientes en lotes de hasta
  100, procesa conflictos y repite hasta un máximo de 8 rondas. Antes de aplicar una página se
  refresca el estado local del registro para que una edición hecha entre `scan` y la aplicación
  no se pierda. Aplicar la misma página dos veces es inocuo.
- Lo aplicado desde la nube deja `pending = 0` y la huella canónica local, así que el siguiente
  `scan` no lo vuelve a subir (sin eco). Una actualización remota de comida conserva la foto
  local; una lápida remota de comida borra la fila y elimina `<id>.dataurl` con la misma limpieza
  que usa la app al borrar una comida.
- Subida: cada registro envía `base_seq = seq` guardada (0 si nunca se sincronizó). Si el
  servidor ve otra `seq`, no escribe y devuelve la versión almacenada como conflicto; el motor la
  fusiona y reintenta. Reintentar el mismo lote tras perder la respuesta es idempotente (el
  servidor reconoce el mismo contenido del mismo dispositivo y devuelve la `seq` existente).
- Registros con `schema_version` mayor que la que entiende la app se conservan en el servidor y
  se saltan/reportan; no se borran ni se degradan.
- Cuando la app aprende un `schema_version` nuevo, el cursor vuelve a 0 una vez para recoger lo que
  la versión anterior tuvo que saltarse.
- Un registro que no se puede enviar (demasiado grande o ilegible) se informa, sigue pendiente y no
  bloquea a los demás; cada envío lleva como máximo 100 registros y 4 MiB.
- `unlink_account` limpia `sync_state` y `sync_meta` y conserva todos los datos del usuario.
  `delete_account` borra la cuenta en el servidor y luego desvincula localmente sin borrar datos.

## Servidor (Supabase/Postgres)

Tablas en `public`:

- `accounts`: `user_id` PK/FK a `auth.users` con `ON DELETE CASCADE`, `kdf_salt` bytea de 16
  bytes, `key_check` texto, `last_seq` bigint, `consent_version`, `consent_at`,
  `adult_confirmed` (CHECK `is true`), `created_at`.
- `records`: PK `(user_id, record_id)`, `seq`, `edited_at_ms`, `device_id`, `deleted`,
  `schema_version`, `payload` texto; CHECK de tamaño (payload nulo si y solo si es lápida;
  sobre de 1 B a 1 MiB; id/dispositivo de 1 a 128 caracteres sin controles), único
  `(user_id, seq)` e índice `(user_id, seq)`.

Funciones `SECURITY DEFINER` con `search_path = ''` y `auth.uid()` (nunca reciben user id):

- `get_account()`: sal, key-check y última secuencia del llamador (o `null`).
- `create_account(sal hex, key_check, consent_version, consent_at_ms, adult_confirmed)`: crea
  la fila una sola vez; exige `adult_confirmed = true`.
- `push_records(jsonb)`: bloquea la fila de `accounts` del llamador (`FOR UPDATE`) para que las
  secuencias se hagan visibles en orden y sin huecos; rechaza lotes de más de 100; valida
  tamaño/versión; aplica cuota; para cada registro compara `base_seq` con la `seq` guardada
  (conflicto con la versión almacenada si difiere), reconoce reintentos idempotentes y asigna la
  siguiente `seq`. Es atómica por llamada. Límites: **20 000 filas** y **64 MiB** de sobres por
  usuario, **100 registros por lote**, **1 MiB por sobre**; `schema_version` aceptada 1..1000.
- `pull_records(after_seq, limit)`: página ordenada por `seq` (máximo 500, por defecto 200).
- `delete_account()`: borra `auth.users`; `accounts` y `records` caen por cascada.

RLS activado y forzado en `accounts` y `records`, con política de solo lectura
`auth.uid() = user_id`. La escritura solo ocurre por funciones; `authenticated` únicamente tiene
`SELECT` en tablas y `EXECUTE` en las funciones. `anon` no tiene `USAGE` en `public`, ni permisos
en tablas ni en funciones; los grants por defecto se revocan explícitamente.

### Qué ve el servidor

El servidor (y quien administre la base) ve: id opaco de registro, `seq`, instante de edición
(`edited_at_ms`), id de dispositivo, lápida, `schema_version`, tamaño del sobre, sal de cuenta,
key-check cifrado, consentimiento y correo de la cuenta. **No** ve comidas, medidas, rutinas,
metas, productos, textos de ajustes, claves de IA ni fotos. El detalle del modelo de amenaza de
cifrado está en `docs/cloud-crypto.md`.

## API pública para la tarea siguiente

En `calorias_core::cloud_sync`:

- `SyncEngine::new(log, photos_dir, transport, master_key, user_id)` y
  `SyncEngine::with_clock(...)` (reloj inyectable para pruebas).
- `async fn link_account(&mut self, access_token, &ConsentInfo) -> Result<LinkOutcome, SyncError>`;
  crea o verifica la cuenta (sal y key-check), vincula localmente y hace la primera
  sincronización (unión, nube gana en conflictos nunca sincronizados).
- `fn scan(&mut self) -> Result<ScanReport, SyncError>` (sin red; llamar tras guardar).
- `async fn sync_once(&mut self, access_token) -> Result<SyncReport, SyncError>`.
- `fn unlink_account(&mut self) -> Result<(), SyncError>`.
- `async fn delete_account(&mut self, access_token) -> Result<(), SyncError>` (servidor y
  desvincula; conserva datos locales).
- `fn device_id(&mut self) -> Result<String, SyncError>`.
- Tipos: `ConsentInfo { consent_version, consent_at_unix_ms, adult_confirmed }`,
  `LinkOutcome`, `SyncReport`, `ScanReport`, `SkippedRecord`, `SkipReason`, `SyncError`.
- Transporte: `CloudTransport` (async, mismo estilo que los puertos existentes) y
  `SupabaseTransport::new(base_url, publishable_key)` con errores tipados
  `TransportError::{Network, Unauthorized, Quota, Conflict, SchemaTooNew, SchemaTooOld, Server,
  InvalidConfig}`. Solo acepta HTTPS, salvo `http://127.0.0.1`, `localhost` o `[::1]` para
  desarrollo local. Los errores y la depuración nunca incluyen tokens ni datos.
- `cloud_crypto`: `MasterKey::record_id_key()`, `RecordIdKey::record_id(kind, local_id)` y
  `MasterKey::account_salt()`.

## Cómo ejecutar en local o autoalojado

La instancia alojada usa Supabase en región UE (ver `docs/legal/owner-checklist.md`); la URL y la
clave publicable son parámetros de `SupabaseTransport`, de modo que cualquiera puede apuntar a su
propia instancia. **Nunca** se suben claves secretas ni project ids al repositorio.

Requisitos locales: CLI de Supabase y Docker. El `supabase/config.jsonc` de este repo deja
desactivados realtime, storage, studio, analytics y smtp para arrancar solo db, auth y rest
(kong como puerta de API):

```bash
supabase start -x realtime,storage-api,imgproxy,mailpit,postgres-meta,studio,edge-runtime,logflare,vector,supavisor
supabase db reset            # aplica supabase/migrations y seed vacío
supabase status -o env       # API_URL, ANON_KEY/PUBLISHABLE_KEY, DB_URL
```

Pruebas SQL (RLS, aislamiento entre usuarios, anon, secuencias concurrentes, conflictos,
idempotencia, cuota y borrado en cascada):

```bash
supabase/tests/run_sql_tests.sh
```

Prueba de extremo a extremo con el adaptador real y dos usuarios locales (ignorada por defecto;
requiere el stack local arrancado):

```bash
supabase/tests/run_e2e.sh
```

Al terminar: `supabase stop`. En una instancia autoalojada, aplicar solo
`supabase/migrations/20261222000000_cloud_sync.sql` y exponer PostgREST con las funciones RPC;
las políticas RLS y los `REVOKE`/`GRANT` del final de la migración son parte del contrato de
seguridad y no se deben omitir.
