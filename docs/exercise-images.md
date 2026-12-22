# Imágenes de referencia de ejercicios

La app muestra una imagen de referencia por ejercicio (inicio y final del movimiento).

## Fuente de datos

- Dataset abierto [`yuhonas/free-exercise-db`](https://github.com/yuhonas/free-exercise-db).
- La app empaqueta solo un índice liviano generado desde `dist/exercises.json`:
  `crates/calorias-core/data/exercise_index.json` con `id` y nombre en inglés de cada
  ejercicio (897 entradas, ~60 KiB). Se genera extrayendo únicamente `id` y `name` del
  JSON original.
- Gemini elige un `reference_id` del índice al generar la rutina o al resolver rutinas
  guardadas sin id. Todo id devuelto se valida contra el índice; un id inválido se
  descarta (`None`).

## Imágenes

- Las imágenes **no** se incluyen en el repositorio ni en el APK.
- Se descargan en tiempo de ejecución, solo desde:
  `https://raw.githubusercontent.com/yuhonas/free-exercise-db/main/exercises/<id>/<frame>.jpg`
  con `frame` 0 o 1 y `<id>` existente en el índice (lo que impide inyección de rutas).
- Solo se acepta HTTPS, host exacto `raw.githubusercontent.com`, sin redirecciones a otros
  hosts, cuerpo máximo de 1 MiB, `Content-Type: image/jpeg` y bytes mágicos JPEG.
- Cada imagen se guarda en caché local en el directorio de datos de la app
  (`exercise-images/<id>/<frame>.jpg`). Si no hay red o la descarga falla, se devuelve un
  error claro y la interfaz muestra un marcador de posición.
- Las imágenes son para uso personal dentro de la app.

## Licencia

- Los **datos** del dataset (`free-exercise-db`) están publicados bajo la licencia
  **Unlicense**.
- La **licencia de las imágenes no está confirmada** por el proyecto original; por eso no
  se redistribuyen y solo se descargan en ejecución para uso personal. Si se aclara o
  cambia la licencia, revisar esta decisión antes de distribuirlas.

## Módulos y comandos

- `crates/calorias-core/src/exercise_index.rs`: índice empaquetado y validación de ids.
- `crates/calorias-core/src/exercise_image.rs`: URLs permitidas, validación JPEG y
  descarga con límites.
- `src-tauri/src/backend.rs`: caché en disco, DTO y resolución cache-first.
- Comandos Tauri: `resolve_routine_references` (resolución única de rutinas guardadas sin
  id; idempotente; si falla no toca la rutina) y `exercise_image(payload{reference_id,
  frame})` (devuelve un data URL JPEG desde caché o descarga).
