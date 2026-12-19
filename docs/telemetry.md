# Telemetría de diagnóstico

Telemetría **apagada por defecto**. Sirve para depurar la app durante las pruebas: el teléfono
envía eventos al recolector del PC y la app nunca habla con nadie si el interruptor está apagado.

## Nunca se envía

- La clave de Gemini ni el token de telemetría (se redactan de cualquier texto, junto con
  patrones `AIza…`, `AQ.…`, `key=…` y `Bearer …`).
- La foto original: como mucho una miniatura JPEG (lado mayor 256 px, calidad 60, ≤ 80 KB) y solo
  con nivel «Completo» **e** «Incluir fotos» activados.
- Datos de salud (peso, estatura, cintura, etc.) fuera del nivel «Completo».

## Niveles

- **Básico** (`"basic"`): errores, tiempos, navegación y conteos. Lista blanca de campos por tipo
  de evento; descarta `input`, `output`, `prompt`, `response`, `transcript`, `items`,
  `product_name`, `text`, `photo`, `parsed`, `product` y la miniatura.
- **Completo** (`"full"`, por defecto al encender): además entradas/salidas de Gemini (recortadas a
  20 000 caracteres por texto), producto de código de barras, resumen de comida y medidas.

## Formato de evento

Cada línea de `telemetry-queue.jsonl` (y cada elemento de `events` en la petición) es:

```json
{
  "id": "32 hex únicos",
  "ts": "2026-12-18T15:04:05.123Z",
  "kind": "gemini | barcode | updater | action | app_start | panic | nav | ui_error | js_error | model_test | user_action | test",
  "session_id": "32 hex por arranque",
  "seq": 1,
  "level": "basic | full",
  "app_version": "0.4.2",
  "device": {"model": "…", "manufacturer": "…", "android": "…", "locale": "…"},
  "screen": "hoy",
  "duration_ms": 123,
  "ok": true,
  "data": {}
}
```

La cola local vive en el directorio de datos de la app, tiene tope de 500 eventos o 2 MiB (descarta
los más viejos), se escribe de forma atómica (temporal + rename) e ignora líneas corruptas.

## Contrato con el recolector

`POST <url_base>/v1/events`

- Cabeceras: `Authorization: Bearer <token>`, `Content-Type: application/json`.
- Cuerpo: `{"events":[…]}` con ≤ 100 eventos y ≤ 512 KiB por petición.
- Respuestas: `200 {"accepted":N,"duplicates":M}` (se borran los eventos enviados), `401` (pausa
  hasta cambiar la configuración; estado «token inválido»), `413` (divide el lote), `429` (respeta
  `Retry-After`), `5xx`/red/timeout (reintento con espera exponencial 5 s → 300 s con jitter).
- La URL debe ser `https://` (o `http://` solo en `127.0.0.1`, `localhost` o `[::1]`), ≤ 300
  caracteres, sin usuario:clave, sin fragmento ni consulta; se quita `/` final y `/v1/events`.
- Envío: cada 10 s o al llegar a 20 eventos pendientes; timeout total 10 s, conexión 5 s.
- Apagar la telemetría no borra la cola, solo deja de enviarla; «Borrar cola» sí la elimina.

## Comandos Tauri (para Ajustes > Diagnóstico)

- `telemetry_get_config() -> { enabled, url, level, include_photos, has_token }`
- `telemetry_set_config({ enabled, url, level, include_photos, token? }) -> misma config` — `token`
  solo se cambia si viene en el payload; cadena vacía lo borra.
- `telemetry_status() -> { state, enabled, queue_len, dropped, corrupt_lines, last_ok_at, last_error, next_retry_in_s }`
  con `state` ∈ `off | unconfigured | active | sending | retry_wait | token_invalid`.
- `telemetry_send_test() -> "OK · N evento(s) aceptado(s)"` o causa en español («Sin conexión»,
  «Tiempo agotado», «Token rechazado (401)», «Dirección no válida», «El servidor respondió N»).
- `telemetry_clear_queue()`
- `telemetry_event({ kind, data?, screen?, ok?, duration_ms? })` con `kind` ∈
  `nav | ui_error | js_error | model_test | user_action` y `data` ≤ 8 KiB.

Claves de ajustes: `telemetry.enabled`, `telemetry.url`, `telemetry.token`,
`telemetry.level`, `telemetry.include_photos`.
