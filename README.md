<p align="center">
  <img src="assets/logo.svg" width="220" alt="sôma">
</p>

<h3 align="center">Tu balance de calorías, en una foto.</h3>

<p align="center">
  Registra lo que comes con una foto, texto, voz o código de barras, ve cuántas calorías te quedan hoy y sigue tu progreso. Gratis y sin cuenta obligatoria: tus datos se quedan en tu teléfono, salvo que actives la nube cifrada.
</p>

<p align="center">
  <a href="https://github.com/Santiago1809/soma/releases/latest"><img alt="Última versión" src="https://img.shields.io/github/v/release/Santiago1809/soma?label=versi%C3%B3n&color=FF5C00"></a>
  <img alt="Android 10+" src="https://img.shields.io/badge/Android-10%2B-3DDC84">
  <img alt="Hecho con Rust" src="https://img.shields.io/badge/hecho%20con-Rust-DEA584">
  <a href="LICENSE"><img alt="Licencia MIT" src="https://img.shields.io/badge/licencia-MIT-2E2E2E"></a>
</p>

<p align="center">
  <img src="landing/src/assets/pantallas/hoy-despues.webp" width="24%" alt="Pantalla Hoy, con las calorías que quedan">
  <img src="landing/src/assets/pantallas/historial.webp" width="24%" alt="Historial de calorías por día">
  <img src="landing/src/assets/pantallas/progreso.webp" width="24%" alt="Progreso de peso y cintura">
  <img src="landing/src/assets/pantallas/rutina.webp" width="24%" alt="Rutina de gimnasio, un ejercicio por tarjeta">
</p>

<p align="center"><sub>Pantallas reales con datos de ejemplo.</sub></p>

---

## Descarga

| | |
|---|---|
| **Sitio web** | [aioniq-soma.vercel.app](https://aioniq-soma.vercel.app/) |
| **Última versión** | [Releases · última versión](https://github.com/Santiago1809/soma/releases/latest) |
| **APK directo (v0.5.5)** | [soma-0.5.5.apk](https://github.com/Santiago1809/soma/releases/download/v0.5.5/soma-0.5.5.apk) · 290 MB |
| **Todas las versiones** | [github.com/Santiago1809/soma/releases](https://github.com/Santiago1809/soma/releases) |

**Instalación**

1. Descarga el APK desde tu teléfono Android (10 o superior).
2. Ábrelo y, si Android lo pide, permite instalar apps desde ese origen.
3. Abre sôma y toca **Activar IA gratis**. Solo necesitas tu cuenta de Google y tener 18 años o más. Hay un límite de análisis por día.

**¿Prefieres tu propia clave?** Elige el proveedor en *Ajustes* y pégala. Se guarda cifrada solo en tu dispositivo y el teléfono habla directo con el proveedor.

| Proveedor | Dónde se obtiene la clave | Costo |
|---|---|---|
| **Gemini** | [Google AI Studio](https://aistudio.google.com/apikey) | Puedes empezar gratis |
| **OpenAI** | [platform.openai.com](https://platform.openai.com/api-keys) | Pagas a OpenAI por uso |
| **Anthropic** | [platform.claude.com](https://platform.claude.com/settings/keys) | Pagas a Anthropic por uso |

**Actualizaciones:** dentro de la app, *Ajustes → Buscar actualización* descarga e instala la versión más reciente. No hace falta volver a esta página.

> sôma se distribuye como APK de depuración firmado con una clave local. Es un proyecto personal: instálalo solo si confías en el origen.

## Qué hace

**Registrar sin fricción**
- **Foto:** reconoce los alimentos del plato, estima cantidades y calorías, y te deja revisar y corregir antes de guardar.
- **Texto y voz:** escribe o dicta «dos arepas con queso y un jugo de naranja». El dictado funciona **sin conexión**, en el teléfono, con modelos que descargas bajo demanda.
- **Código de barras:** consulta [Open Food Facts](https://world.openfoodfacts.org) y permite crear productos propios.
- **Varios alimentos en una sola comida:** desde «Revisa y guarda» añade otro alimento por foto, galería, texto, voz o código de barras; se suman a la misma comida y se guardan juntos.
- **Cada alimento con su medida:** gramos o mililitros, según corresponda.

**Calorías investigadas, no inventadas**
Cuando un alimento no es evidente, un *consejo* de tres opiniones decide si el dato se conoce o hay que **buscarlo en la web**. Cada ítem muestra **«Investigado»** (con enlace a la fuente) o **«Estimado»**. La búsqueda web funciona con Gemini; con OpenAI y Anthropic los valores quedan como «Estimado». Se puede desactivar en Ajustes.

**Tu proveedor de IA, tu elección**
Gemini, OpenAI o Anthropic, con el modelo elegido desde una lista que puedes actualizar.

**Saber cuánto necesitas**
- Meta diaria con **Mifflin-St Jeor** y tu nivel de actividad.
- **Gasto adaptativo:** con tus pesajes y lo que registras, sôma calcula tu gasto real y ajusta la meta con prudencia.
- Ritmo seguro: el déficit nunca supera el 25 % del gasto ni el 1 % del peso corporal por semana, con un piso de seguridad.

**Ver tu progreso**
- **Hoy:** cuántas calorías te quedan, macros y un **widget** en la pantalla de inicio.
- **Historial:** cuándo alcanzaste y cuándo pasaste tu meta (7, 14, 30, 90 días o todo), promedio y racha, comparando cada día con la meta que tenías entonces.
- **Progreso:** gráficos de peso y cintura, IMC y estimación de grasa corporal.

**Entrenar**
- **Rutina de gimnasio generada** según tus días, nivel, equipo y limitaciones.
- **Máquinas por foto:** fotografía las máquinas de tu gimnasio, la IA las identifica en español y la rutina usa solo esa lista más ejercicios de peso corporal; puedes corregirla, agregar o quitar máquinas antes de crear la rutina.
- Un **ejercicio por tarjeta**, con deslizar o botones, **imágenes de referencia** de cómo se hace, marcas de series y registro de pesos (solo donde tiene sentido: el cardio y el peso corporal no piden kilos).
- **Foto de la comida a pantalla completa**, para guardarla en la galería o compartirla.

**Tus datos, portables**
- *Ajustes → Tus datos* exporta una copia `soma-copia-AAAA-MM-DD.soma` (con o sin fotos) a un archivo que tú eliges guardar o compartir; opcionalmente se protege con una contraseña que cifra todo el archivo en el teléfono (sin ella no hay recuperación).
- Al importar se muestra antes una vista previa; puedes **fusionar** (añade lo que falta sin duplicar) o **reemplazar todo**, con confirmación y una copia automática de seguridad que puedes restaurar. Nunca se incluyen las claves de IA.

**Hecha con cuidado**
- Interfaz oscura, tipografía legible y objetivos táctiles amplios; probada con letra al 200 %.
- Confirmación antes de cancelar o borrar cualquier cosa.
- Navegación con historial: el botón Atrás hace lo esperable.

## Privacidad

- **Funciona completa sin cuenta.** Comidas, peso y rutinas viven en una base SQLite en tu teléfono. Puedes llevarte una copia a un archivo (exportar/importar) o compartirla; las copias nunca incluyen claves de IA.
- **La nube es opcional.** Entras con Google y tus datos se cifran en el teléfono antes de subir, con una frase de 24 palabras que solo tienes tú ([cómo funciona](docs/cloud-sync.md)). Las fotos y las claves de IA no se suben.
- **La IA gratis es opcional.** Lo que pides analizar pasa por el servidor de sôma, que no lo guarda, y llega al plan gratis de Gemini: **Google puede leerlo y usarlo para mejorar sus productos**. Si no quieres eso, usa tu propia clave.
- **Tu clave de IA es tuya:** se guarda cifrada en tu teléfono con Android Keystore, no sale en copias de seguridad y solo se usa para llamar al proveedor que elegiste ([detalles](docs/ai-keys.md)).
- **Qué sale del teléfono, y solo cuando lo pides:**
  - la foto o el texto de una comida, a la IA gratis o a tu proveedor;
  - tu perfil, meta, medidas y preferencias, a tu proveedor, si generas una rutina (la IA gratis solo recibe rango de edad, actividad, meta y preferencias);
  - las fotos de las máquinas de gimnasio, al mismo destino, para identificarlas; no se guardan en el teléfono;
  - nombres de alimentos, para buscar sus calorías en la web, si usas tu clave de Gemini;
  - el código de barras, a Open Food Facts.
- **Política completa:** [aioniq-soma.vercel.app/privacidad](https://aioniq-soma.vercel.app/privacidad).
- Las descargas (actualizaciones, modelos de voz, imágenes de ejercicios) solo se aceptan desde orígenes permitidos, con tamaño máximo y verificación de contenido.

## Cómo está hecha

| Capa | Tecnología |
|---|---|
| Núcleo de dominio | Rust (`crates/calorias-core`): reglas, plan, historial, rutinas, adaptadores Gemini / OpenAI / Anthropic / Open Food Facts / SQLite |
| App Android | [Tauri 2](https://tauri.app) + plugins Kotlin (instalador, widget, voz, fotos, documentos) |
| Interfaz | [Leptos](https://leptos.dev) (Rust → WebAssembly) con [Trunk](https://trunkrs.dev) |
| Dictado | [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) con Moonshine (español), Whisper o Parakeet |
| Sitio web | [Astro](https://astro.build) y GSAP, en [`landing/`](landing/), publicado en [aioniq-soma.vercel.app](https://aioniq-soma.vercel.app/) |
| Diseño | Sistema oscuro propio; prototipos en [`design/`](design/) |

El desarrollo se verifica con más de 500 pruebas automáticas, `clippy` sin avisos y una revisión de accesibilidad en todas las pantallas ([`scripts/a11y-check.mjs`](scripts/a11y-check.mjs)).

## Compilar desde el código

Requisitos: Rust estable, `trunk`, `cargo tauri`, Android SDK + NDK 30, JDK.

```bash
cargo test --workspace                      # pruebas
cargo clippy --workspace --all-targets -- -D warnings
(cd ui && trunk build --release)            # interfaz
node scripts/a11y-check.mjs                 # accesibilidad (requiere ui/dist)
cargo tauri android build --debug --target aarch64
```

Las librerías nativas de voz se descargan con `scripts/fetch-sherpa-libs.sh`. Para publicar una versión: `scripts/publish-release.sh <versión> "<notas>"`.

Para el sitio web: `cd landing && pnpm install && pnpm dev`.

Si vas a colaborar, empieza por [`AGENTS.md`](AGENTS.md) (cómo trabajar aquí) y [`CONTEXT.md`](CONTEXT.md) (qué es el proyecto y en qué estado está).

## Créditos

- Datos de productos: [Open Food Facts](https://world.openfoodfacts.org) (ODbL).
- Imágenes de ejercicios: [free-exercise-db](https://github.com/yuhonas/free-exercise-db), descargadas en uso y guardadas en caché local; no se redistribuyen con la app (ver [`docs/exercise-images.md`](docs/exercise-images.md)).
- Reconocimiento: Google Gemini, OpenAI o Anthropic. Búsqueda: Google Gemini. Dictado: sherpa-onnx y los modelos Moonshine, Whisper y Parakeet.

## Estado

Proyecto personal en desarrollo activo. Las versiones se publican en [Releases](https://github.com/Santiago1809/soma/releases).

## Licencia

El código de sôma se publica bajo la licencia [MIT](LICENSE). Los datos, modelos de voz, fuentes (Syne y DM Sans, SIL OFL 1.1) y demás recursos de terceros conservan sus propias licencias.
