# Documentos legales de sôma

> No es asesoría legal ni afirma cumplimiento. Un abogado debe revisar la política y la pantalla de permiso antes de abrir la nube al público.

sôma funciona completa sin cuenta. La nube es opcional: entra con Google, vive en Supabase (Fráncfort, `eu-central-1`) y guarda el contenido cifrado en el teléfono.

| Qué | Dónde |
| --- | --- |
| Política de privacidad y de tratamiento de datos (texto único) | [`landing/src/pages/privacidad.astro`](../../landing/src/pages/privacidad.astro), publicada en `https://aioniq-soma.vercel.app/privacidad` |
| Pantalla de permiso | `CloudConsentView` en `ui/src/main.rs`; diseño en `design/index.html`, pantalla `nube` |
| Registro de tratamientos y encargados | [`registro-de-tratamientos.md`](registro-de-tratamientos.md) |
| Qué hacer ante un incidente | [`breach-runbook.md`](breach-runbook.md) |
| Pendientes del responsable | [`owner-checklist.md`](owner-checklist.md) |

El texto de la política existe en un solo lugar. No lo copies aquí.

## Versiones

`version` en `privacidad.astro` y `CONSENT_VERSION` en `src-tauri/src/cloud/worker.rs` llevan el mismo valor. El servidor guarda en cada cuenta la versión aceptada, la hora y la confirmación de mayoría de edad.

Si cambian los datos, la finalidad o quién los recibe, sube la versión en ambos lugares y anuncia el cambio antes de aplicarlo. La app todavía no vuelve a pedir el permiso a cuentas existentes: hay que implementarlo antes de un cambio de ese tipo.

| Versión | Cambio |
| --- | --- |
| `2026-12-cloud-v1` | Primera pantalla de permiso; solo se usó en pruebas |
| `2026-12-cloud-v2` | Agrega responsable, contacto, derechos, carácter voluntario y enlace a la política |
| `2026-12-v3` | Agrega la IA gratis: qué se envía, por dónde pasa, qué no se guarda y cómo desactivarla |
| `2026-12-v4` | sôma solo en Colombia: se comprueba el país por IP, sin guardarlo. Se cierra la IA gratis, que nadie más que el responsable llegó a activar |

## Normas consultadas

- [Ley 1581 de 2012](https://www.funcionpublica.gov.co/eva/gestornormativo/norma.php?i=49981): arts. 6 (datos sensibles), 8 (derechos), 12 (deber de informar), 14 y 15 (consultas y reclamos), 26 (transferencias).
- [Decreto 1074 de 2015](https://www.funcionpublica.gov.co/eva/gestornormativo/norma.php?i=76608#sp2): arts. 2.2.2.25.2.3, 2.2.2.25.3.1, 2.2.2.25.3.3 y 2.2.2.25.5.1.
