# Registro de actividades de tratamiento (ROPA) y encargados

> **BORRADOR — plantilla por revisar por un abogado antes de su uso.** No es asesoría legal. No afirma certificación ni cumplimiento. Sustituye los marcadores `[...]`. `policy_version: 2026-12-21.1`.

Responsable: `[NOMBRE_RESPONSABLE]` · `[DIRECCION]` · `[CORREO_CONTACTO]` · Región: `[REGION_SERVIDOR]`.

## 1. Registro de tratamientos

| # | Actividad | Datos | Categoría de titulares | Finalidad | Base jurídica (GDPR) | Base (Colombia) | Destinatarios / encargados | Transferencias | Retención |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | Uso local sin cuenta | Comidas, fotos, medidas, perfil, plan, rutinas, ajustes, dictados | Usuarios de la app | Mostrar la app; ningún tratamiento por parte del responsable | No aplica: no hay tratamiento por el responsable; datos en el dispositivo | Ley 1581 art. 2(a), ámbito personal/doméstico; confirmar con abogado | Ninguno | Ninguna | En el dispositivo, mientras el usuario los conserva |
| 2 | Creación y mantenimiento de cuenta | Correo, contraseña gestionada por el proveedor, id de cuenta | Usuarios que activan la nube | Autenticar y recuperar acceso | Art. 6.1(b) (contrato); 6.1(f) para seguridad | Autorización previa, expresa e informada (arts. 3(a), 9, 12) | Supabase; `[PROVEEDOR_CORREO]` | `[REGION_SERVIDOR]`; verificar base para transferencias | Mientras la cuenta esté activa; borrado desde la app |
| 3 | Sincronización cifrada | Comidas, medidas, rutinas, metas, perfil (cifrados en el teléfono) | Usuarios que consienten | Sincronizar entre dispositivos del titular | Arts. 6.1(a) y 9.2(a) (consentimiento explícito para datos de salud) | Autorización explícita para datos sensibles (art. 6(a)); carácter facultativo (art. 12(b)) | Supabase (encargado): solo ciphertext + metadatos | `[REGION_SERVIDOR]` | Hasta retirada o borrado de cuenta |
| 4 | Metadatos de sincronización | Id de registro, versión, `updated_at`, tombstone, `consent_id` | Usuarios que consienten | Resolver conflictos último-escribe-gana y conservar prueba de consentimiento | Art. 6.1(b)/(f) | Art. 17(b) y 12 parágrafo | Supabase | `[REGION_SERVIDOR]` | `[PLAZO_REGISTRO_CONSENTIMIENTO]` |
| 5 | Seguridad y logs del servidor | IP, fecha, resultado de autenticación, errores | Usuarios de la nube | Mantener el servicio seguro | Art. 6.1(f) (interés legítimo; documentar ponderación) | Art. 4(g), 17(d) | Supabase; hosting subencargado | `[REGION_SERVIDOR]` | `[PLAZO_LOGS]` |
| 6 | Correo transaccional | Correo del usuario | Usuarios de la nube | Verificación de correo y recuperación de contraseña | Art. 6.1(b) | Autorización del titular | `[PROVEEDOR_CORREO]` (subencargado) | Según proveedor; verificar | `[PLAZO_LOGS]` |
| 7 | Atención de consultas y reclamos | Correo y contenido del mensaje; identidad del titular | Titulares que escriben | Responder y cumplir plazos legales | Art. 6.1(c) (obligación legal) y 6.1(f) | Arts. 14–16 de la Ley 1581 | `[CORREO_CONTACTO]` | Ninguna | `[PLAZO_SOPORTE]` |
| 8 | Copias de seguridad | Copia de las tablas de la cuenta | Usuarios de la nube | Recuperación ante desastre | Art. 6.1(f) | Art. 17(d) | Supabase | `[REGION_SERVIDOR]` | `[PLAZO_PURGA_BACKUPS]` |
| 9 | Procesamiento de IA (independiente) | Foto o texto que el usuario envía; salida del modelo | Cualquier usuario | Estimar alimentos, calorías, rutinas, responder consultas | El proveedor actúa como responsable independiente; la app solo transmite a petición del usuario | No es tratamiento del responsable | Gemini / OpenAI / Anthropic, según elección del usuario | Según política del proveedor | No conservamos copia; el proveedor aplica la suya |

Notas:

- La frase de 24 palabras y la clave derivada **no** aparecen en ninguna fila: nunca salen del teléfono y el responsable no las trata.
- Las claves de IA **no** aparecen: nunca se sincronizan ni se registran (spec S31/S32).
- Las fotos de comidas solo entran en la fila 3 si hay un opt-in explícito separado (spec S32).

## 2. Encargados y subencargados

| Entidad | Rol | Qué trata | Datos visibles | Base documental | Región |
| --- | --- | --- | --- | --- | --- |
| Supabase | Encargado (alojamiento, base de datos y autenticación) | Cuentas y tablas de sincronización | Correo, metadatos de cuenta, ciphertext + metadatos mínimos, IP/logs | DPA: https://supabase.com/legal/customer-resources/data-processing-addendum (SCCs módulo 2, aviso de incidente «where feasible, within forty-eight (48) hours», cifrado AES-256 en disco) | `[REGION_SERVIDOR]`; regiones de la UE documentadas en https://supabase.com/docs/guides/platform/regions |
| Hosting/subencargados de Supabase | Subencargados | Infraestructura y servicios auxiliares | Según su función | Lista oficial: https://supabase.com/legal/customer-resources/subprocessor-list — **revisar la lista fechada antes de publicar** | Según lista |
| `[PROVEEDOR_CORREO]` | Subencargado | Correo de verificación y recuperación | Correo del usuario | Contrato / DPA pendiente de adjuntar | `[REGION_CORREO]` |
| Gemini / OpenAI / Anthropic | **Responsables independientes**, no encargados | Lo que el usuario decide enviar desde su teléfono | Foto/texto y clave del usuario | Políticas propias de cada proveedor; la app no envía estos datos a nuestros servidores | Según proveedor |

Supabase declara en su documentación que la responsabilidad es compartida: «Supabase secures the underlying infrastructure, while you're responsible for your application's data processing activities, consent flows, and access controls» (https://supabase.com/docs/guides/security/gdpr-compliance). Las afirmaciones de Supabase sobre sus propias certificaciones (https://supabase.com/security) **no** son certificaciones de sôma y no deben repetirse como tales. La elección de región es un control de ubicación, no una garantía de cumplimiento: la propia documentación lo indica en https://supabase.com/docs/guides/platform/regions .

## 3. Controles que deben estar implementados antes de abrir

- RLS en todas las tablas con `auth.uid() = user_id`. Supabase advierte: «A table in an exposed schema without RLS is readable and writable by any role with a grant on it» (https://supabase.com/docs/guides/database/postgres/row-level-security).
- Cifrado en el dispositivo antes de subir; el servidor no recibe la frase ni la clave.
- Plan de purga de copias de seguridad y de logs con plazos reales, no placeholders.
- Registro de consentimiento sin datos personales añadidos (véase `consentimiento-nube.md`).

## 4. Pendiente de verificación

- Contenido real y fecha de la lista de subencargados de Supabase (no se abrió el PDF fechado).
- Identidad y DPA del proveedor de correo.
- Bases de transferencia aplicables a la región elegida y, si procede, declaración de conformidad de la SIC (Ley 1581 art. 26).
- Si la actividad del responsable cae bajo los umbrales del RNBD colombiano (véase `owner-checklist.md`).
