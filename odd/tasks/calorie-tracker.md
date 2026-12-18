Objetivo: app móvil personal y gratuita en Rust, tipo Fitia: foto -> alimentos + calorías, registro diario.
Rama: feat/calorie-tracker · Entrega: ask-on-risk · Runner: `cargo test --workspace`

## Problema

Quiero saber qué como y cuántas calorías consumo tomando una foto, sin pagar una app ni crear cuentas.

## Alcance

- Núcleo Rust (`crates/calorias-core`): dominio, puerto de reconocimiento, adaptador Gemini, registro SQLite local.
- Luego (tareas aparte): toolchain Android, UI móvil Tauri 2 + Leptos, APK instalado en el teléfono.

## Fuera de alcance

Cuentas, backend propio, sincronización en la nube, metas de macros, base de datos de alimentos, código de barras, modelo local en el teléfono.

## Restricciones

- Reconocimiento con Gemini API (decisión del usuario), API key propia del usuario, modelo configurable, por defecto `gemini-3.5-flash-lite`.
- Datos solo en el dispositivo (SQLite).
- Arquitectura hexagonal: el dominio no conoce HTTP ni SQL.
- Plataforma asumida: Android, APK instalado a mano.

## Specs

- S1 Reconocimiento por foto: "necesito con una foto identificar que estoy comiendo y cuantas calorías consumo". Cada alimento reconocido trae nombre (en español), gramos estimados, kcal, proteína, carbohidratos y grasa. El usuario puede corregir los gramos antes de guardar y los nutrientes se reescalan en proporción. Errores de red, de la API (incluye el mensaje de Google) y de respuesta ilegible se distinguen.
- S2 Registro diario: "Basicamente, un clon de fitia". Las comidas se guardan localmente por día (`YYYY-MM-DD` local); el resumen del día suma kcal y macros y muestra lo que falta para una meta de kcal (supuesto: una sola meta numérica). Se puede borrar una comida. La meta, la API key y el modelo se guardan como ajustes.
- S3 Plataforma: "una aplicación movil en rust para mi", "gratuito y solo para mi". Supuesto: Android, sin cuentas ni backend.
- S4 Plan calórico personalizado y progreso físico (pedido 2026-12-18, L17): "Quiero que sea mucho más profesional y personalizado el tema de controlar cuántas calorías debería consumir, porque nunca supo mi peso, nunca supo mi estatura, medidas, por ejemplo, de mi cintura alrededor del ombligo, cuántos centímetros, cosas así. O sea, yo quiero que sea algo personalizado y profesional que realmente me sirva y me dé una buena indicación de cómo es mi proceso físico." Objetivo principal elegido por el usuario: "Perder grasa".
  - Perfil: sexo (mujer/hombre), fecha de nacimiento, estatura (cm), nivel de actividad (sedentario ×1,2 / ligero ×1,375 / moderado ×1,55 / activo ×1,725 / muy activo ×1,9), objetivo (perder grasa / mantener / ganar músculo), ritmo (kg/semana: 0,25 / 0,5 / 0,75; por defecto 0,5 al perder) y peso objetivo opcional. Mediciones por fecha local `YYYY-MM-DD`: peso (kg), cintura a la altura del ombligo (cm), cuello (cm, opcional), cadera (cm, opcional); la última medición alimenta el plan.
  - Cálculo en el núcleo Rust, con pruebas: edad desde fecha de nacimiento y fecha local; BMR Mifflin-St Jeor (hombre: 10·peso + 6,25·estatura − 5·edad + 5; mujer: 10·peso + 6,25·estatura − 5·edad − 161); TDEE = BMR × factor de actividad; déficit/superávit diario = ritmo × 7700 / 7 kcal; déficit de pérdida limitado a 25 % del TDEE; meta = TDEE − déficit / TDEE / TDEE + superávit según objetivo, redondeada a 10 kcal; piso de seguridad 1200 kcal (mujer) o 1500 (hombre), y si se aplica marcar el plan como ajustado. IMC y categoría; relación cintura/estatura y categoría (≤0,50 saludable; 0,50–0,60 elevada; >0,60 alta); % grasa estimado US Navy cuando hay cuello (y cadera en mujer) válido; ritmo real resultante y semanas estimadas a peso objetivo si el objetivo coincide.
  - Progreso: historial de mediciones con upsert por fecha, resumen con primera/última medición, cambio de peso y cintura, cambio semanal promedio y tendencia; pantalla con gráfico de línea simple en el lenguaje visual de `DESIGN.md`.
  - Persistencia: `CREATE TABLE IF NOT EXISTS measurements` (migración no destructiva que conserva comidas y ajustes existentes); perfil en settings; validaciones de rangos con mensajes en español.
  - Hoy: la meta diaria mostrada (la Y de "Llevas X de Y kcal", estados vacío/excedido) usa la meta calculada cuando existen perfil y última medición; sin plan conserva la meta de respaldo (setting `goal_kcal`/2000) y muestra aviso para crear el plan. Ajustes reemplaza el campo manual "Meta diaria" por una tarjeta "Tu plan" con meta actual, objetivo/ritmo y botones «Editar mi plan» y «Ver progreso» (o «Crear mi plan»).
- S5 Análisis rápido de fotos y comida por texto libre (pedido 2026-12-18, L19): "Estoy notando que se está demorando mucho en identificar la imagen y dar la información de las calorías. Le acaba de tomar una foto a un paquete craqueña, si ya lleva unos 40 segundos, diría que un minuto más o menos, en lo que sigue analizando la imagen y da la información. Se queda simplemente la imagen en la pantalla Nueva Comida, identificando alimentos y así. Necesitamos optimizar esto. Además, en caso de que no se vaya a subir una imagen, sería bueno tener una opción de texto libre de escribir. Por ejemplo, me tomé un batido de frutos rojos con yogur griego, sin azúcar, en un vaso de 250 mililitros, por ejemplo. Y también en eso calcular más o menos las calorías."
  - Foto más rápida: redimensionar/comprimir en el WebView antes de enviarla (lado mayor ≤1536 px, JPEG calidad ~0,82; si la foto no se puede decodificar, conservar la original) para reducir el IPC y la subida; añadir timeouts al cliente Gemini (conexión 10 s, total ~45 s) de modo que una petición colgada termine en error de red reintentable; reutilizar lo más posible el cliente HTTP. Los errores siguen mapeándose a `sin-red`/`api`/`ilegible`.
  - Comida por texto: botón visible en Hoy (junto a cámara y galería) que abre la pantalla `texto` («Describe tu comida») con un textarea y ejemplo; envía la descripción a Gemini para estimar alimentos (nombre en español, gramos, kcal, macros) y reutiliza Analizando → Revisar → Guardar → Hoy y las pantallas de error. Sin foto: Analizando/errores/Revisar muestran la descripción en lugar de la foto; al guardar no hay foto; en Hoy/Detalle se muestra un marcador neutro sin foto. Debe soportar cantidades en texto (p. ej. «vaso de 250 mililitros»).
- S6 Actualización dentro de la app vía GitHub Releases (pedido 2026-12-18, L30): "Control de versiones, algún hook que revise la versión de la app y la compare con la ultima publicada y que de esta manera notifique cuando hay una nueva versión disponible y que al abrirla, la app descargue la nueva versión y le muestre ya la opción de actualizar al usuario como se hace normalmente cuando descargas un apk."
  - Fuente de verdad: `latest.json` publicado como asset del último release del repo público `Santiago1809/app-calorias`: `{version, version_code, apk_url, sha256, size_bytes, notes}` en `https://github.com/Santiago1809/app-calorias/releases/latest/download/latest.json`; APK como asset `soma.apk` en la misma release; URL directa `https://github.com/Santiago1809/app-calorias/releases/latest/download/soma.apk`.
  - Al abrir la app (automático y silencioso si falla) y desde Ajustes «Buscar actualización»: consulta el manifiesto con timeouts cortos; compara la versión publicada con la versión de la app (`package_info().version`, hoy 0.2.0) usando semver; si hay una mayor, muestra la tarjeta «Nueva versión X disponible» con botón «Actualizar» y «Ahora no». Además Ajustes muestra «Actualizaciones» con la versión instalada y el botón de buscar.
  - Al tocar «Actualizar»: descarga el APK desde `apk_url` (solo HTTPS de GitHub releases) a la caché de la app con límite de tamaño y verifica `sha256`/tamaño; muestra estado «Descargando actualización…» (spinner/deshabilitado). Al terminar invoca el instalador de Android mediante plugin nativo Kotlin (FileProvider + `ACTION_VIEW` con `application/vnd.android.package-archive` + `REQUEST_INSTALL_PACKAGES`); si falta permiso «Instalar apps desconocidas» para sôma, abre los ajustes correspondientes y avisa; si el instalador no se puede abrir, ofrece abrir la URL del release en el navegador. Conserva datos (misma firma/paquete).
  - Script `scripts/publish-release.sh` (o equivalente) para publicar cada versión: construye APK arm64 debug, calcula sha256/tamaño/versionCode, genera `latest.json`, crea/actualiza el release de GitHub con `soma.apk` y `latest.json` y muestra el enlace. Requiere `gh` autenticado; no sube claves.
  - Prueba: comprobar que 0.2.0 detecta una release 0.2.1, descarga, lanza el instalador y actualiza conservando datos; errores de red/parseo se muestran en Ajustes y son silenciosos al abrir.

## Superficies de edición (T1-T3)

```
Cargo.toml
crates/calorias-core/Cargo.toml
crates/calorias-core/src/**
```

## Verificación

```
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

## Spec T5 — UI Tauri 2 + Leptos

Construir la app real en el repo, con Tauri 2 (shell Android) + Leptos CSR compilado a `wasm32-unknown-unknown` + `calorias-core`, usando `design/` y `DESIGN.md` como contrato visual y de copy.

- **Referencia visual:** reutilizar `design/soma.css` tal cual (copiar a `ui/soma.css`) y las fuentes self-hosted de `design/fonts/` (Syne, DM Sans). Viewport de referencia 360×800; misma paleta Aioniq, Syne/DM Sans, radios, seams y reglas de `DESIGN.md` (naranja solo para captura, débitos y corrección sin guardar).
- **Pantallas (mismos estados que `design/index.html`):**
  - `hoy`: saldo "Te quedan hoy" en Syne 68px, "Llevas X de Y kcal", fila de macros (Proteína/Carbos/Grasa), extracto de comidas con hora, alimentos, débito naranja y saldo corrido (`quedaban`/`quedan`), pie "La próxima comida saldrá de X", dock con «Tomar foto» + galería.
  - `vacio` (día sin comidas, conserva macros en 0), `primera-vez` (sin API key: aviso + «Ir a Ajustes») y `excedido` ("Pasaste tu meta por X", conserva macros).
  - `analizando` (foto + skeletons mientras Gemini responde; cancelar vuelve a Hoy).
  - Errores distintos con la foto visible y acciones de recuperación: `sin-red` (red), `api` (rechazo de Gemini, muestra el mensaje de Google en la línea `code`), `ilegible` (respuesta sin alimentos). Botones: «Reintentar» y «Descartar»; `api` ofrece «Abrir Ajustes».
  - `revisar`: foto, lista de alimentos (nombre, macros, gramos editables, kcal), total «Resta», «Te quedarán», «Guardar comida». Editar gramos recalcula nutrientes en proporción (`FoodItem::with_grams`) y marca la fila en naranja hasta guardar; el hint lo explica. Guardar añade la comida al final del extracto y vuelve a Hoy con el saldo actualizado.
  - `detalle`: foto 16:9, «Restó», macros, alimentos y «Borrar esta comida» completo sobre el pliegue; borrar devuelve las kcal a Hoy.
  - `ajustes`: meta diaria (kcal), clave de Gemini (campo password con «Mostrar»/«Ocultar», hit ≥48px), modelo (default `gemini-3.5-flash-lite`); «Guardar ajustes» persiste en SQLite y vuelve a Hoy.
- **Foto:** usar el camino validado en L11: `<input type="file" accept="image/*" capture="environment">` para cámara y `<input type="file" accept="image/*">` para galería, leídos con FileReader; conservar la foto (preview) en analizando y errores. Sin plugins de cámara nativos.
- **Puente Tauri (comandos en `src-tauri`):** llamar a `calorias-core`; abrir `MealLog::open` en el directorio de datos de la app; mapear `RecognizeError::{Network, Api, BadResponse}` a las tres pantallas de error; settings `goal_kcal`, `api_key`, `model`; `meals_on(fecha local YYYY-MM-DD)`, `daily_summary`, `add_meal`, `delete_meal`; fecha local del teléfono.
- **Sin tocar `crates/calorias-core`:** si falta una API en el núcleo, Pi reporta el hueco exacto al orquestador en vez de ampliar superficies.
- **Herramienta de build:** falta instalar un bundler de Leptos (`trunk` o `cargo-leptos`); lo instala el orquestador antes de lanzar T5.

### Superficies de edición (T5)

```
Cargo.toml
Cargo.lock
ui/**
src-tauri/**
```

## Tasks

| ID | Specs | Ruta | Estado | Evidencia |
|----|-------|------|--------|-----------|
| T1 | S1,S2 | orquestador (antes de delegar) | hecho | `domain.rs`: nutrientes, reescalado, resumen diario + tests |
| T2 | S1 | orquestador (antes de delegar) | hecho | `recognition.rs` (puerto) + `adapters/gemini.rs` + tests |
| T3 | S2 | Pi deepseek-v4.1-flash (delegado) | hecho, sin commit | `adapters/sqlite.rs` + 5 tests; `cargo test` 14/14 y clippy exit 0 (re-corridos por el orquestador) |
| T4 | S3 | orquestador | hecho | rustup 1.29.4 + aarch64-linux-android, SDK (platforms 35/36, build-tools 37.0.0, NDK 30.0.16248370), dx 0.7.12; APK smoke instalado y abierto en SM-A127M (Android 13) |
| D1 | S3 | orquestador (Impeccable) | hecho | Dirección «El saldo del día»; `design/index.html` + `design/soma.css` + `design/fonts/`; 11 capturas 360×800; revisión final Impeccable (Pi mimo-v2.6-flash) = ship; `DESIGN.md` + `.impeccable/design.json` |
| T5 | S1-S3 | Pi deepseek-v4.1-flash (delegado) | en curso | UI Tauri 2 + Leptos: pantallas de `design/` conectadas a `calorias-core`, foto por input file validado en L11 |
| T6 | S3 | — | pendiente | compilar e instalar APK en el teléfono |
| T7 | S4 | Pi deepseek-v4.1-flash (delegado) | hecho | `plan.rs` (Mifflin-St Jeor, TDEE, déficit/topes/piso, IMC, cintura/estatura, US Navy, semanas a meta, progreso), sqlite perfil+measurements con migración; RED 23 fallos → GREEN 38 tests core, 67 workspace, clippy 0 |
| T8 | S4 | orquestador (Impeccable) | hecho | Prototipo: `sin-plan`, `plan` (meta 2.000, desglose BMR/TDEE/déficit, IMC/cintura-estatura/US Navy, formulario completo), `progreso` (resumen, gráfico de peso, historial, nueva medición), `ajustes` con tarjeta Tu plan; capturas 360×800 + full; `impeccable detect --json` = `[]` |
| T9 | S4 | Pi deepseek-v4.1-flash (delegado) | hecho | `load_plan_overview`/`save_plan`/`save_measurement`; `load_today.has_plan` + meta calculada; pantallas Mi plan, Progreso y Ajustes con tarjeta; 41+15+27=83 tests, clippy 0, trunk build ok, APK 355 MB (reiniciado con nuevo modelo a pedido del usuario; TDD parcial declarado) |
| T10 | S3,S4 | — | pendiente | compilar APK arm64, instalar y probar en el Galaxy |
| T11 | S5 | Pi deepseek-v4.1-flash (delegado) | hecho | `estimate_text` en `FoodRecognizer` + `build_text_request`; prompt de texto/esquema compartido; cliente reqwest con connect 10 s / total 45 s → `Network`; 4 tests nuevos; core 41 tests, workspace verde, clippy 0 |
| T12 | S5 | orquestador (Impeccable) | hecho | Prototipo: botón lápiz en dock de Hoy/vacío/excedido; pantallas `texto`, `analizando-texto`, `revisar-texto`; estilos `.textarea`, `.quote`, `.thumb.placeholder`; capturas 360×800; `impeccable detect --json` = `[]` |
| T13 | S5 | Pi deepseek-v4.1-flash (delegado) | hecho | Compresión WebView ≤1536 px JPEG 0.82 con fallback; `analyze_text` + pantalla de texto y flujo sin foto; logo en cabecera y favicon; 89 tests (41+17+31), clippy 0, trunk ok, APK 356 MB; falta prueba en dispositivo |
| T14 | S5 | — | pendiente | compilar APK, instalar y medir tiempos de foto/texto en el Galaxy |
| T15 | S6 | orquestador (Impeccable) | hecho | Prototipo `hoy-actualizar` (tarjeta Nueva versión 0.3.0 con Actualizar/Ahora no), sección Actualizaciones en Ajustes, estilos `.update-card` e icono `i-download`; capturas 360×800; `impeccable detect --json` = `[]` |
| T16 | S6 | Pi deepseek-v4.1-flash (delegado) | hecho | Updater completo (check/download/install/open), plugin Kotlin `InstallerPlugin`, permiso REQUEST_INSTALL_PACKAGES, UI tarjeta/Ajustes; 103 tests adversarios verdes, clippy 0, trunk ok, APK 360 MiB; falta prueba real en teléfono |
| T17 | S6 | orquestador | en curso | `scripts/publish-release.sh` listo; **v0.2.0 publicada** (soma.apk 360 MiB + latest.json, URL directa verificada). Falta instalar 0.2.0 en el teléfono y publicar v0.2.1 de prueba para validar el aviso/descarga/instalador |

## Log

- L1 (2026-12-18) Usuario: "Vamos a hacer una aplicación movil en rust para mi, necesito con una foto identificar que estoy comiendo y cuantas calorías consumo. Basicamente, un clon de fitia pero gratuito y solo para mi"
- L2 (2026-12-18) Usuario eligió "Gemini API (Recomendado)" como motor de reconocimiento.
- L3 Entorno: rustc 1.100.1 de Arch (sin rustup), Java 21, adb; sin SDK/NDK de Android ni `dx`.
- L4 (2026-12-18) Usuario: "Recuerda, tu orquestas y delegale a mis modelos de pi (deepseek 4.1, hy-4, mimo-2.6-flash)". Herdr no corre → delegación por T3 `delegate_task` al proveedor Pi. Disponibles: `opencode-go/deepseek-v4.1-flash`, `opencode-go/mimo-v2.6-flash`; hy-4 no aparecía con ese nombre. T1-T2 los escribió el orquestador antes de este mensaje.
- L5 (2026-12-18) Usuario aprobó la spec: "Aprobar, DeepSeek 4.1". T3 delegado a Pi `opencode-go/deepseek-v4.1-flash`.
- L6 (2026-12-18) Usuario: "el modelo al que me refería es hy4-flash jejej". Disponible en Pi como `opencode-go/hy4-flash`.
- L7 (2026-12-18) T3 revisado: diff dentro de superficies, `cargo test --workspace` exit 0 (14 passed), `cargo clippy ... -D warnings` exit 0, re-corridos por el orquestador. RED no observado por criterio (pruebas e implementación en el mismo lote, declarado por Pi). `MealLog::open(path)` con archivo real sin probar. Sin commit: entrega la decide el usuario.
- L8 (2026-12-18) Usuario autorizó: "Y si, te autorizo instalar todo lo necesario de T4". Toolchain instalada; vars en ~/.zshrc. Crate `dioxus` llega a 0.7.10 (dx 0.7.12 avisa incompatibilidad, compila igual).
- L9 (2026-12-18) Spike de foto en Dioxus 0.7.10 Android: `input type=file` con handler Dioxus devuelve vacío (Dioxus intercepta y su diálogo no existe en Android); input HTML crudo + FileReader vía eval tampoco abre selector aunque `RustWebChromeClient.onShowFileChooser` existe. Usuario lo probó con el dedo: "C" (no se abrió nada). Bloquea T5 hasta elegir enfoque de cámara.
- L10 (2026-12-18) Usuario eligió "Tauri 2 + Leptos (Recomendado)" para la UI. Spike de cámara con Tauri en curso antes de escribir la spec de T5.
- L11 (2026-12-18) Spike Tauri 2 (tauri-cli 2.13.1) en SM-A127M: `input type=file accept=image/*` abre galería y con `capture=environment` abre cámara; FileReader recibe los bytes. Usuario: "Si, funciona". Camino de foto para T5 validado.
- L12 (2026-12-18) Usuario: "/impeccable diseña la aplicación con Paleta de Aioniq: Fondo principal #0D0D0D, Superficies y cards #1A1A1A, Bordes #2E2E2E, Primario (CTA y acentos) #FF5C00, Texto principal #FFFFFF. Tipografía: Syne para títulos, DM Sans para cuerpo e interfaz." Nombre de la app: "sôma". Respuestas: "Hoy primero", "Revisar y confirmar", rapidez sobre precisión, evitar infantil/gamificado, frío tipo hoja de cálculo, ruido comercial. Dirección elegida en la página de decisión: "El saldo del día" (extracto con saldo corrido). PRODUCT.md escrito; prototipo en `design/` (index.html, soma.css reutilizable por Leptos, fuentes self-hosted). Revisión final de Impeccable en curso.
- L13 (2026-12-18) Revisión final de Impeccable (Pi `opencode-go/mimo-v2.6-flash`, vio las 10 capturas): 5 hallazgos bloqueantes. Corregidos en un lote: iconos de aviso a `--text-2` (naranja solo para CTA, débito y corrección sin guardar); fila de macros restaurada en `vacio` y `excedido`; pantalla nueva `ilegible` (tercer error distinto de PRODUCT.md); `.grams` y botón «Mostrar» a 48px; `detalle` con foto 16:9 para que «Borrar esta comida» quepa sobre el pliegue. Menor: copy «La próxima comida saldrá de 1.135», «Llevas 0» sin naranja en `vacio`. 11 capturas recapturadas a 360x800; `impeccable detect --json` = `[]`. Verdict pass delegado a Pi.
- L14 (2026-12-18) Verdict pass de Impeccable (Pi mimo-v2.6-flash): los 5 parches FIXED, sin regresiones; disposición **ship**. Escritos `DESIGN.md` y `.impeccable/design.json` (tokens, componentes ds-*, narrativa); documenter inline (sin agente `impeccable-documenter` en este harness). Spec T5 escrita para Tauri 2 + Leptos; falta instalar bundler (trunk/cargo-leptos) y arranque de T5.
- L15 (2026-12-18) Usuario: "Instala y delega". `trunk 0.22.2` instalado con cargo (~9 min). T5 delegado a Pi `opencode-go/deepseek-v4.1-flash` con superficies `Cargo.toml`, `Cargo.lock`, `ui/**`, `src-tauri/**`; sin teléfono conectado, compila APK pero no instala.
- L16 (2026-12-18) T5 entregado por Pi deepseek-v4.1-flash: workspace con `ui` (soma-ui Leptos 0.8) y `src-tauri`; 11 pantallas; core intacto; fotos en `app_data_dir/photos`; 43 tests pasan; clippy 0; trunk build 0; APK arm64 debug 181 MB en `src-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk`. Spot check del orquestador: `cargo test --workspace` exit 0. `gentle-ai review assess`: high/unassessable por archivos sin trackear (RDD off). Verificador independiente delegado a Pi mimo-v2.6-flash. Sin teléfono conectado aún para T6.
- L17 (2026-12-18) Usuario: "Quiero que sea mucho más profesional y personalizado el tema de controlar cuántas calorías debería consumir, porque nunca supo mi peso, nunca supo mi estatura, medidas, por ejemplo, de mi cintura alrededor del ombligo, cuántos centímetros, cosas así. O sea, yo quiero que sea algo personalizado y profesional que realmente me sirva y me dé una buena indicación de cómo es mi proceso físico." Respuesta a la pregunta de objetivo: "Perder grasa". Spec S4 añadida; tareas T7 (núcleo), T8 (diseño), T9 (UI), T10 (APK) abiertas.
- L18 (2026-12-18) T8 hecho: nuevas pantallas en `design/index.html` y estilos en `design/soma.css` (segmented, select, plan card, trend chart, measure rows); muestra coherente con meta 2.000. T7 delegado a Pi deepseek-v4.1-flash con superficies `crates/calorias-core/**`.
- L19 (2026-12-18) Usuario reportó lentitud de reconocimiento por foto (~40 s–1 min, paquete Craqueña) y pidió optimizar, y agregar opción de texto libre (ejemplo: "me tomé un batido de frutos rojos con yogur griego, sin azúcar, en un vaso de 250 mililitros"). Spec S5 añadida; tareas T11 (núcleo/timeouts), T12 (diseño texto), T13 (UI compresión + texto), T14 (APK y medir) abiertas.
- L20 (2026-12-18) T12 hecho en `design/`: dock de Hoy con botón de texto (lápiz), pantalla `texto` con ejemplo del batido, variantes `analizando-texto` y `revisar-texto` (180 kcal, queda 955). T7 (núcleo del plan) sigue en curso; T11/T13 esperan su API y luego van a Pi.
- L21 (2026-12-18) Preferencia del usuario: "Cuando delegues un agente a implementar, siempre dejalo con el pensamiento minimo posible." Aplicar `target.options.thinking = "low"` en delegaciones de implementación a Pi `opencode-go/deepseek-v4.1-flash` (su mínimo; el modelo `-fast` admite `off`). Guardado en Engram `preferences/delegation-thinking`.
- L22 (2026-12-18) T7 revisado: 67 tests workspace, clippy 0; API reportada. Delegados en paralelo con `thinking: low`: T11 (núcleo texto/timeouts) y T9 (UI plan/progreso); superficies disjuntas. Pendientes T13 (UI compresión foto + flujo texto) y T14 (APK/prueba teléfono).
- L23 (2026-12-18) T11 completado y revisado: `estimate_text(description)` y `build_text_request`; timeouts 10 s/45 s. T9 sigue en curso. Usuario preguntó por actualizaciones sin cable (WiFi); se evaluó: plugin updater de Tauri no soporta Android; opciones: página local WiFi + APK, ADB inalámbrico, GitHub Releases.
- L24 (2026-12-18) Verificador independiente de T5 (Pi mimo-v2.6-flash): **PASS**, sin bloqueantes; re-corrió 43 tests y clippy; observaciones no bloqueantes (errores silenciosos al guardar/borrar foto/ajustes, parseo "1.500", re-serialización de fotos, CSP null). Usuario eligió **GitHub Releases** para actualizar sin cable; repo actual es privado → falta decidir visibilidad (repo público solo de releases vs público vs privado).
- L25 (2026-12-18) Usuario eligió **Hacer público el repo actual**; `gh repo edit` confirmó visibilidad PUBLIC en `https://github.com/Santiago1809/app-calorias`. Plan: publicar el APK final como asset `soma.apk` en GitHub Releases y pasar el enlace `releases/latest/download/soma.apk` para instalar/actualizar desde el celular sin cable (misma firma/paquete → conserva datos). Se hará tras T9/T13.
- L26 (2026-12-18) Logo creado: marca «ô» (anillo naranja #FF5C00 + circunflejo blanco redondeado) sobre fondo #0D0D0D; `assets/icon.svg` (icono app), `assets/logo.svg` (lockup s+ô+ma con Syne 700 en curvas), `assets/mark.svg`; generados iconos Tauri/Android con `cargo tauri icon assets/icon.svg`, fondo adaptativo Android pasado a #0D0D0D; logo usado en cabecera del prototipo (`design/img/logo.svg`, `.brand-logo`). Falta llevarlo a la UI Leptos en T13.
- L28 (2026-12-18) T9 completado (spot check orquestador: 83 tests verdes; APK 355 MB). Delegado T13 con pensamiento mínimo (`thinking: low`) y superficies `Cargo.toml`, `Cargo.lock`, `ui/**`, `src-tauri/**`: compresión/de foto ≤1536 px JPEG 0.82 en WebView, flujo de texto libre con `estimate_text`, flujo sin foto, y logo en cabecera/UI. Tras T13: T14 APK + GitHub Release.
- L29 (2026-12-18) T13 completado (reporte Pi con thinking low): foto comprimida ≤1536 px/JPEG 0.82, `analyze_text`+pantalla texto, flujo sin foto, logo en cabecera; 89 tests verdes, clippy 0, APK 356 MB. Siguiente: T14 bump versión/rebuild, release GitHub `soma.apk` y prueba en teléfono.
- L30 (2026-12-18) Usuario: "Sabes que si quiero hacer ya? 1. Control de versiones, algún hook que revise la versión de la app y la compare con la ultima publicada y que de esta manera notifique cuando hay una nueva versión disponible y que al abrirla, la app descargue la nueva versión y le muestre ya la opción de actualizar al usuario como se hace normalmente cuando descargas un apk". Spec S6 añadida; tareas T15 (diseño tarjeta/ajustes), T16 (updater + plugin instalador), T17 (script release + publicar/probar). Versión de app 0.2.0 con versionCode 2000; APK arm64 182 MB listo.
- L31 (2026-12-18) T15 hecho: prototipo de tarjeta de actualización en Hoy y sección Actualizaciones en Ajustes; capturas revisadas. T16 (updater + instalador Android) delegado a Pi con pensamiento mínimo.
- L32 (2026-12-18) Creado `scripts/publish-release.sh` (bump tauri.conf version, build APK arm64 debug, genera `latest.json` con versionCode/sha256/size/notes, publica release con `soma.apk` y `latest.json`). T16 delegado a Pi con thinking low (updater + plugin Kotlin instalador); pendiente publicar v0.2.0 tras T16.
- L33 (2026-12-18) Usuario: "Dile al agente que no use TDD, que vaya directo y luego haga las pruebas, pero deben ser pruebas que realmente reten a romper la app y no pruebas basicas, es decir, test adversarial". Instrucción enviada a T16 en curso (steer); guardada en Engram `preferences/adversarial-tests`.
- L34 (2026-12-18) T16 completado y spot check orquestador (103 tests: 41 core + 28 soma + 34 UI). Publicando release v0.2.0 con updater.
- L36 (2026-12-18) Usuario reportó scroll horizontal en «Mi plan». Causa: `.form` con columna grid `auto` tomaba el max-content (segmented/select) y desbordaba a 546 px en 360. Corrección: `.form { grid-template-columns: minmax(0,1fr) }`, `.field`/`.field-grid > .field`/`.input`/`.seg` con `min-width:0`, `.field-grid { grid-template-columns: repeat(2, minmax(0,1fr)) }`, `.seg button` `flex:1 1 0`/`min-width:0`/texto con salto de línea, select `width/max-width:100%` + ellipsis. Copiado `design/soma.css` → `ui/soma.css`; verificado con Chromium headless 360×800 con mock: Mi plan y Progreso `scrollWidth=360`, sin elementos desbordados. Versión 0.2.1.
- L35 (2026-12-18) Publicado release **v0.2.0** con updater (assets `soma.apk` sha256 c0c5e2b5... y `latest.json` 0.2.0/2000); `latest.json` y descarga directa verificados por HTTPS. Sin teléfono conectado. Próximo: usuario instala 0.2.0 desde el enlace; luego publicar v0.2.1 y probar actualización in-app.
- L37 (2026-12-18) Usuario: "Cambia a Gemini 3.5 Flash Lite". Probado con su key (no guardada): `gemini-3.8-flash` daba 503/high demand y timeout; `gemini-3.5-flash-lite` respondió HTTP 200 en 2,56 s con el batido de frutos rojos + yogur griego (150 g, 140 kcal; frutos rojos 100 g, 50 kcal). `DEFAULT_MODEL` cambiado a `gemini-3.5-flash-lite`; `stored_model` migra el valor guardado `gemini-3.8-flash` al nuevo default; UI/fallback, prototipo y PRODUCT actualizados. Release 0.2.2.
- L38 (2026-12-18) Usuario: tarjeta de actualización no salió y «Buscar actualización» quedó cargando. Causa encontrada: `reqwest 0.13` en Android usa `rustls-platform-verifier`, que requiere inicialización JNI+Kotlin que la app no hacía; los HTTPS desde Rust (updater y Gemini) podían fallar/colgarse. Corrección: `calorias_core::http::client_builder()` usa en Android `use_preconfigured_tls` con `rustls` + raíces Mozilla `webpki-roots` (sin platform-verifier); aplicado en `GeminiRecognizer` y en `updater::build_client`. Verificado en host con la misma config TLS contra `latest.json` de GitHub; 104 tests y clippy OK. Release 0.2.3.
- L39 (2026-12-18) Respuesta a ¿por qué 0.2.2 pesa menos que 0.2.0?: ambos contienen 928 archivos, un solo `lib/arm64-v8a/libsoma_lib.so` (~186 MB) y el mismo contenido sin comprimir (~201,8 MB); 0.2.0 (376,8 MB) tenía ~183 MB de relleno de ceros dentro del ZIP por empaquetado incremental; 0.2.1/0.2.2 (193,6 MB) se empaquetaron limpios. No falta ninguna función ni ABI.
