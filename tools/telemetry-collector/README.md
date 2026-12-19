# Recolector de telemetría de Soma

Servidor pequeño en Python (solo librería estándar) que recibe los eventos de
diagnóstico de la app y los guarda como JSONL por día en el PC. Se ejecuta a
mano, no es un servicio del sistema y no requiere `sudo`.

## Qué hace

- Escucha **solo** en `127.0.0.1:7878` (o `::1` si se pide con `--bind`; nunca
  `0.0.0.0` ni `::`).
- Expone ese puerto a internet con un **túnel rápido de Cloudflare**
  (`cloudflared tunnel --url http://127.0.0.1:7878 --no-autoupdate`), sin
  cuenta ni dominio. La URL pública tiene la forma
  `https://<palabras>.trycloudflare.com` y **cambia en cada arranque**.
- Rutas: `POST /v1/events` (requiere `Authorization: Bearer <token>`) y
  `GET /health` (sin autenticación, responde solo `{"ok":true}`).
- El token se genera la primera vez en `~/.config/soma-telemetry/token`
  (permisos `0600`) y nunca se imprime salvo con `scripts/telemetry.sh token`.
- Guarda los eventos en `~/.local/share/soma-telemetry/events-YYYYMMDD.jsonl`
  (archivo `0600`, carpeta `0700`), con `received_at` y la IP del cliente.
- Antes de guardar redacta claves (`AIza...`, `AQ....`, `key=...`,
  `Bearer ...`) y recorta cadenas de más de 100 000 caracteres.
- Limita a 1 MiB por petición, 200 eventos por petición, 10 s de lectura
  máxima, 30 peticiones autenticadas por minuto y 5 fallos de token en 60 s
  (bloqueo de 15 min por IP). Tope total de almacenamiento: 500 MB (507 si se
  supera). Rota por día y borra archivos con más de 14 días al arrancar.
- Acepta el `Host` de `*.trycloudflare.com`, `127.0.0.1` y `localhost`
  (cualquier otro recibe 421) y, solo si la conexión viene del túnel local,
  usa `CF-Connecting-IP` como IP real del cliente.

## Arranque

```bash
scripts/telemetry.sh start           # instala cloudflared si falta y arranca todo
scripts/telemetry.sh token           # muestra URL pública y token (¡secretos!)
scripts/telemetry.sh status          # estado del recolector, túnel y URL
scripts/telemetry.sh url             # URL pública vigente
scripts/telemetry.sh tail 50         # últimos 50 eventos legibles (jq si existe)
scripts/telemetry.sh tail -f         # seguir eventos en vivo
scripts/telemetry.sh prune           # borrar archivos de más de 14 días
scripts/telemetry.sh stop            # detener túnel y recolector
```

`install-tunnel` descarga el binario oficial de `cloudflared` para Linux
amd64/arm64 en `~/.local/share/soma-telemetry/bin/cloudflared` (0755), sin
`sudo` y sin tocar el `PATH`; verifica su sha256 contra el `digest` publicado
por la API de releases de GitHub y aborta si no está disponible. Si el túnel se
cae, no se reinicia solo: `status` lo indica y hay que volver a ejecutar
`start` (con URL nueva).

## Conectar el teléfono

1. Ejecuta `scripts/telemetry.sh start` en el PC.
2. Ejecuta `scripts/telemetry.sh token` y copia la URL y el token.
3. En la app: **Ajustes > Diagnóstico**, activa la telemetría y pega la URL del
   recolector y el token. El nivel «Básico» envía errores, tiempos y
   navegación; el nivel «Completo» añade contenido de llamadas a Gemini,
   búsquedas, transcripciones y consultas.
4. Si reinicias el recolector, la URL pública cambia: vuelve a pegar la nueva.

## Modelo de amenazas

La URL pública es difícil de adivinar, pero puede ser escaneada en internet,
por eso el `Host` se valida y las peticiones sin token se rechazan con retraso
y bloqueo por IP. La seguridad depende de **dos secretos**: la URL aleatoria y
el token. Cloudflare termina TLS y, en principio, puede ver el tráfico en claro
al pasar por su red; por eso el nivel «Básico» no manda contenido personal y
«Completo» es solo para depurar. Si te molesta que la URL cambie en cada
arranque, la alternativa es un túnel con dominio estable (Tailscale Funnel o
ngrok).

## Qué se guarda y cómo borrarlo

Solo se guardan los eventos que la app envía (con la redacción del servidor
como segunda barrera), en `~/.local/share/soma-telemetry/events-*.jsonl`. El
token está en `~/.config/soma-telemetry/token` y el estado/logs en
`~/.local/state/soma-telemetry/`.

- `scripts/telemetry.sh prune` borra los archivos de más de 14 días.
- Para borrarlo todo: `scripts/telemetry.sh stop` y elimina las carpetas
  `~/.local/share/soma-telemetry`, `~/.config/soma-telemetry` y
  `~/.local/state/soma-telemetry`.

El token y la URL son **secretos** y el repositorio y los APK son **públicos**:
nunca van en el código ni en el repositorio. Todo lo generado en `~/.config`,
`~/.local/share` y `~/.local/state` queda fuera del control de versiones; el
`.gitignore` también excluye `__pycache__` y `*.jsonl`.

## Pruebas

```bash
python3 -m unittest discover -s tools/telemetry-collector -v
```
