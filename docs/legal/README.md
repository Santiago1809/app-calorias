# Documentos legales de sôma — índice

> **BORRADOR — plantilla por revisar por un abogado antes de su uso.** Este paquete no es asesoría legal. No afirma certificación ni cumplimiento. Describe controles y obligaciones que deben confirmarse con asesoría jurídica antes de abrir el servicio de nube.

> **Estado (2026-12-21):** la nube y las cuentas están pospuestas (spec S32). Estos documentos se conservan como borradores para cuando se active un servicio alojado; hoy la app guarda todo en el dispositivo y ofrece exportar/importar en archivos (S34).

## Alcance

sôma funciona por completo sin cuenta: los datos se guardan en el teléfono. La sincronización en la nube es **opcional**, se activa solo con consentimiento explícito y, cuando está activa, el propietario aloja la instancia (Supabase, región `[REGION_SERVIDOR]`). El contenido de salud se cifra en el teléfono antes de subir; la frase de recuperación de 24 palabras nunca sale del dispositivo. Las claves de IA y las fotos no se sincronizan.

Los documentos son plantillas: los corchetes `[...]` son marcadores de posición que el propietario debe sustituir. No se inventa la identidad del responsable.

| Documento | Para qué sirve |
| --- | --- |
| `politica-de-privacidad.md` | Información al interesado (GDPR arts. 13–14), derechos, retención, transferencias, y secciones CPRA y Washington My Health My Data. |
| `politica-de-tratamiento-de-datos.md` | Política de tratamiento conforme a Ley 1581 de 2012 y Decreto 1377 de 2013 / DUR 1074 de 2015 (Colombia). |
| `consentimiento-nube.md` | Texto exacto de la pantalla de consentimiento granularity y modelo de registro de consentimiento. |
| `breach-runbook.md` | Procedimiento de incidentes: detección, triage, GDPR arts. 33–34, SIC y notificación estatal de EE. UU. |
| `registro-de-tratamientos.md` | Registro de actividades de tratamiento (ROPA) y lista de encargados/subencargados. |
| `owner-checklist.md` | Decisiones y gestiones pendientes del propietario antes de abrir el servicio. |

## Regla de versionado

Todos los documentos comparten una única cadena `policy_version`, por ejemplo `2026-12-21.1`. Esa misma cadena se escribe en cada registro de consentimiento (véase `consentimiento-nube.md`) y se muestra en la política publicada.

- Cambio de redacción que afecte a lo que se informa o se consiente → nueva `policy_version`.
- Corrección ortográfica sin cambio de contenido → se puede mantener la versión; documenta el cambio en el historial de este README.
- Un cambio de versión **no** sustituye el consentimiento ya otorgado: el registro histórico conserva la versión con la que se dio. Si el cambio afecta finalidades, destinatarios o Transferencias, hay que pedir consentimiento de nuevo y registrar la nueva versión.
- La URL pública donde se publican estos documentos es `[DOMINIO_POLITICAS]`; debe ser la misma que se enlaza desde la app y desde el registro de consentimiento.

## Historial de versiones

| policy_version | Fecha | Cambio |
| --- | --- | --- |
| `2026-12-21.1` | `[FECHA_VIGENCIA]` | Borrador inicial (S33 / T60). |

## Fuentes

Las afirmaciones legales se citan con URL en cada documento. Las fuentes son textos oficiales (EUR-Lex / GDPR-info como reproducción del Reglamento, SIC, legislación de Washington, CPPA, Supabase). Donde no se pudo verificar una afirmación con una fuente primaria, el documento lo dice explícitamente.
