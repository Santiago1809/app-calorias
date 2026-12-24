# Motor y servidor de sincronización opcional (S41)

Módulo Rust: `crates/calorias-core/src/cloud_sync/` (motor, transporte y tipos) y
`crates/calorias-core/src/cloud_sync.rs` (API pública). Acceso, bóveda, hilo de trabajo y comandos
Tauri: `src-tauri/src/cloud/` (`auth.rs`, `session.rs`, `worker.rs`, `env.rs`,
`google_plugin.rs`). Plugin Android: `GoogleSignInPlugin.kt`.
Esquema: `supabase/migrations/20261222000000_cloud_sync.sql`.
Este documento cubre el **motor de sincronización**, el **acceso con Google**, la **sesión y la
bóveda del dispositivo**, el **hilo de trabajo y los comandos Tauri** y el **esquema del servidor**.
La UI de las pantallas de cuenta vive aparte; el contrato de comandos es el de la sección
«Acceso, sesión y comandos Tauri».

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
- `sync_meta(key, value)` con `cursor`, `device_id`, `account` y `last_sync_ms` (hora de la última
  sincronización terminada, solo para mostrarla).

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
  la fila una sola vez; exige `adult_confirmed = true`. S47: si `cf-ipcountry` no es `CO`,
  devuelve `{"created": false, "reason": "region"}` sin escribir y borra el usuario de
  `auth.users` solo si no tiene fila en `accounts` ni en `free_ai_users`; quien ya tiene
  cuenta conserva el resultado de siempre (`{"created": false}`) y no se borra. El país no se
  guarda; `cf-ipcountry` es la única fuente (nunca `x-forwarded-for`). Sincronizar, leer,
  subir, borrar y `free_ai_forget` funcionan desde cualquier país.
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

## API pública del motor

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

## Acceso, sesión y comandos Tauri (S43)

### Configuración de compilación

`src-tauri/build.rs` lee `src-tauri/cloud.env` (ignorado por git; nunca se confirma y su contenido
no se cita ni se registra) con `SOMA_CLOUD_URL`, `SOMA_CLOUD_PUBLISHABLE_KEY` y
`SOMA_GOOGLE_WEB_CLIENT_ID`, y los pasa con `cargo:rustc-env`. Si el archivo falta o está
incompleto la app compila igual con `available=false`: `cloud_status()` lo informa, la fila
«Cuenta y nube» no aparece y ningún comando de cuenta sale a la red. `scripts/publish-release.sh`
aborta con un mensaje claro si el archivo falta o está incompleto, sin imprimir sus valores.

### Permiso y Google

El orden es: permiso (tres casillas obligatorias: mayoría de edad, datos de salud y pérdida de la
frase; se validan en Rust antes de tocar Google o la red) → Google → cuenta nueva o cuenta
existente. `GoogleSignInPlugin.kt` usa Credential Manager con `GetSignInWithGoogleOption` y el
client id web; se registra desde Rust sin permiso ACL, así que la WebView no puede invocarlo. El
token de Google solo cruza a Rust y nunca se registra.

Por intento, Rust genera un nonce aleatorio de 32 bytes (hex de 64 caracteres): a Google le pasa
`SHA-256` en hex y a Supabase, en `POST /auth/v1/token?grant_type=id_token` con
`provider=google`, le envía el original. Cancelar en Google devuelve `outcome: "cancelled"` sin
error. Los errores nativos distinguen cancelado, sin cuenta/Play Services, sin red, app no
reconocida y otros. Google informa como «cancelado» (`[16] Account reauth failed`) una configuración
errónea: el cliente OAuth **Android** debe tener el paquete `com.soma.calorias.debug` y el SHA-1 de la
firma del APK, estar en el mismo proyecto que el cliente web, y la pantalla de consentimiento debe ser
externa.

Cuenta nueva: Rust genera una frase BIP-39 de 24 palabras y tres posiciones distintas al azar;
la frase solo vive en memoria (`Zeroizing`) hasta `cloud_create` correcto y nunca se guarda ni se
copia al portapapeles. Cuenta existente: la sal y el `key_check` se leen del servidor, se deriva
la clave con la frase escrita y se verifica antes de guardar nada en la bóveda.

### Sesión y bóveda

La sesión (`access_token`, `refresh_token`, caducidad, `user_id`, correo) y la clave maestra
(`MasterKey::export_bytes`: 32 bytes de clave + 16 de sal) viven **solo** en la bóveda S42
(`cloud.session` y `cloud.master_key`), nunca en SQLite, archivos, copias, logs, errores ni
`Debug` (se redactan). El `user_id` de la respuesta de auth ata sesión, vínculo local y clave: no
se mezclan sesiones, vínculos ni claves de cuentas distintas.

Refresco: a falta de 60 s de la caducidad o tras un 401 (una vez). Un solo refresco a la vez (lo
serializa el hilo de trabajo). El refresh token rota y la sesión nueva se guarda en la bóveda
**antes** de usar el token nuevo; si la escritura falla, queda en memoria un momento y se reintenta
sin lanzar peticiones con el token nuevo. Sin red no se cierra la sesión. Si el refresco es
rechazado, el estado pasa a `signed_out`: se conservan la clave maestra, el vínculo local y los
datos; entrar con la misma cuenta de Google reanuda sin pedir la frase, y con otra cuenta se
rechaza sin cambiar nada.

### Hilo de trabajo (motor)

Un hilo propio con runtime `tokio` current-thread y su propia conexión SQLite a `soma.db`
(comandos por canal). Nunca se retiene el `Mutex<MealLog>` de la UI durante la red. Ambas
conexiones usan WAL, `busy_timeout` de 30 s y transacciones de escritura `IMMEDIATE`, de modo que
no aparece «database is locked» ni se pierden comidas. Sincroniza al abrir, al volver a primer
plano (`RunEvent::Resumed` en Android; la UI también puede llamar `cloud_sync_now`), tras cada
escritura con `kick()` (agrupa 3 s) y a mano. Si el hilo no puede arrancar, la app abre igual con
`available=false`. Los comandos que escriben datos sincronizados
(`save_meal`, `delete_meal`, `save_plan`, `save_measurement`, `save_routine`,
`resolve_routine_references`, `save_exercise_log`, `save_custom_product`,
`delete_custom_product`, `save_settings`, `import_backup_file`, `restore_safety_backup` y los que
registran la meta diaria) llaman a `kick()`; sin cuenta es un no-op y no arranca red. Reintento con
espera creciente hasta 15 min; nunca dos sincronizaciones a la vez. Guardar una comida no espera
a la red.

Si llegan cambios remotos se refresca el widget (`soma-widget.json`) y se emite
`cloud-changed` con `{data_changed: true}`; los cambios de estado emiten `{data_changed: false}`.
La pantalla visible decide no tocar un formulario o una revisión a medias.

### Cerrar sesión, borrar cuenta, teléfono restaurado

- Cerrar sesión: espera o cancela la sincronización en curso (el hilo está serializado), revoca la
  sesión en el servidor si hay red, borra sesión y clave de la bóveda, desvincula en local y
  conserva datos del teléfono y nube.
- Borrar cuenta: exige red y respuesta del servidor; si falla no desvincula y se avisa. Si va
  bien borra la cuenta y los registros en el servidor, la bóveda y el vínculo local, conservando
  los datos del teléfono. También vale a mitad de «escribe tu frase». «Perdí mi frase» usa lo
  mismo.
- Teléfono restaurado/clonado: vínculo en SQLite sin clave en la bóveda = no vinculado; se
  desvincula en local (nuevo `device_id`) sin borrar datos ni crear lápidas. Si la bóveda está
  ilegible temporalmente no se desvincula. Un fallo a mitad de activar (cuenta creada en el
  servidor, primera sincronización fallida) deja el teléfono vinculado con aviso y reintento; si
  no llegó a vincularse, al entrar otra vez se pide la frase. Si al importar o restaurar una copia
  detectas que estás vinculado, la UI añade el aviso de que también cambiará en la nube y en tus
  otros teléfonos.

### Contrato de comandos

`cloud_status()` → `{available, state:"off"|"linked"|"signed_out", email?, syncing,
last_sync_ms?, error?, skipped}`; `cloud_sign_in({adult, health, phrase_loss})` →
`{outcome:"new"|"existing"|"linked"|"cancelled", words?:[24], check?:[3 posiciones 1..24]}`;
`cloud_create({answers:[3]})`, `cloud_enter({phrase})`, `cloud_sync_now()`,
`cloud_sign_out()`, `cloud_delete_account()` → estado; `cloud_cancel_setup()` → estado. Los
errores son `String` en español para la persona y nunca incluyen tokens, frase ni clave. Evento
Tauri `cloud-changed` con `{data_changed: bool}`.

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
