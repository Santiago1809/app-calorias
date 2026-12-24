# Registro de tratamientos y encargados

> No es asesoría legal. Responsable y contacto: los de la [política publicada](../../landing/src/pages/privacidad.astro).

## Tratamientos

La IA gratis está cerrada desde la 0.5.6: sus filas aplican solo al responsable, con sus propios datos.

| Actividad | Datos | Finalidad | Quién los recibe | Conservación |
| --- | --- | --- | --- | --- |
| Cuenta | Correo, identificador de Google y, si Google los incluye, nombre y foto | Reconocer la cuenta | Supabase (encargado); Google confirma la identidad | Hasta borrar la cuenta |
| Sincronización | Comidas, medidas, perfil, plan, metas, rutina, ejercicio, productos propios y ajustes permitidos, cifrados en el teléfono | Sincronizar los teléfonos del titular | Supabase: solo contenido cifrado | Hasta borrar la cuenta |
| Metadatos | Identificador opaco, secuencia, hora de edición, identificador del dispositivo, tamaño, marca de borrado | Ordenar cambios y resolver conflictos | Supabase | Hasta borrar la cuenta |
| Autorización | Versión, hora y mayoría de edad | Probar la autorización | Supabase | Hasta borrar la cuenta (por confirmar con abogado) |
| IA gratis: análisis | Fotos y textos que la persona pide analizar; para una rutina, rango de edad, actividad, meta y preferencias. Sin nombre, correo, peso ni medidas | Responder el análisis | Supabase y Google (Gemini, plan gratis), que puede usarlos para mejorar sus productos con revisión humana | sôma no los guarda; Google aplica sus plazos |
| IA gratis: autorización | Correo e identificador de Google, versión, hora y mayoría de edad | Probar la autorización | Supabase | Hasta desactivarla |
| IA gratis: conteo | Número de análisis por día | Aplicar el límite | Supabase | 30 días o hasta desactivarla |
| País | Código de país que Cloudflare o Vercel deducen de la IP, al activar la IA gratis, analizar, crear la nube o descargar desde la página | Ofrecer sôma solo en Colombia | Cloudflare (proveedor de Supabase), Vercel | sôma no lo guarda |
| Registros del servidor | IP, dispositivo, hora y resultado | Seguridad y fallas | Supabase | 1 día en el plan Free ([precios](https://supabase.com/pricing)) |
| Solicitudes por correo | Correo y contenido del mensaje | Responder consultas y reclamos | Google, que aloja el buzón | 1 año después de resolverlas |

No hay copias de seguridad automáticas en el plan Free. Si se cambia de plan, hay que revisar los plazos y actualizar la política.

La frase de 24 palabras y las claves de IA de la persona nunca llegan al servidor. Las fotos solo pasan por él si usa la IA gratis, y no se guardan. Con clave propia, Gemini, OpenAI y Anthropic, igual que Open Food Facts y GitHub, reciben peticiones directas del teléfono y no son encargados nuestros.

## Encargados

| Entidad | Qué hace | Documento |
| --- | --- | --- |
| Supabase | Base de datos y acceso, en Fráncfort | [Acuerdo de tratamiento](https://supabase.com/legal/customer-resources/data-processing-addendum), firmado según el responsable (2026-12-24); [subencargados](https://supabase.com/legal/customer-resources/subprocessor-list) |
| Google (Gemini) | Analiza lo enviado a la IA gratis, posiblemente en Estados Unidos. También lo usa para fines propios, así que no actúa solo como encargado | [Condiciones de la API](https://ai.google.dev/gemini-api/terms) |
| Vercel | Aloja la página web; recibe la IP de quien la visita | Términos del proveedor |
