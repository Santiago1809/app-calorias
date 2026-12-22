# Política de privacidad

> **BORRADOR — plantilla por revisar por un abogado antes de su uso.** No es asesoría legal. No afirma certificación ni cumplimiento. Sustituye todos los marcadores `[...]` antes de publicar. `policy_version: 2026-12-21.1`.

**Vigencia:** `[FECHA_VIGENCIA]` · **Versión:** `2026-12-21.1` · **Publicada en:** `[DOMINIO_POLITICAS]`

## 1. Quién es el responsable

El responsable del tratamiento de los datos de la cuenta y de la instancia alojada en la nube es:

- Responsable: `[NOMBRE_RESPONSABLE]`
- Contacto de privacidad: `[CORREO_CONTACTO]`
- Dirección postal: `[DIRECCION]`
- Delegado de protección de datos (DPO): `[DPO_O_NO_PROCEDE]`. El artículo 13.1(b) del GDPR exige dar el contacto del DPO «where applicable»; si no se ha designado, este apartado debe decirlo expresamente y el abogado debe confirmar si en el caso concreto procede designarlo. Fuente: https://gdpr-info.eu/art-13-gdpr/

Cuando usas la app **sin cuenta**, los datos se guardan solo en tu dispositivo y no somos responsables de tratamiento alguno de esos datos: no los recibimos. La política de tratamiento en Colombia indica que la ley no se aplica a bases de datos mantenidas en un ámbito exclusivamente personal o doméstico (SIC, https://www.sic.gov.co/informacion-sobre-la-proteccion-de-datos-personales); la aplicación de esa exclusión a esta app debe confirmarla el abogado.

## 2. Qué datos tratamos y con qué finalidad

### 2.1 Datos en el dispositivo (sin cuenta)

Comidas, foto de cada comida, medidas (peso, cintura, cuello, cadera), perfil, objetivos, plan calórico, rutinas, ajustes, dictados y productos propios. No salen del teléfono salvo las peticiones que tú inicias a proveedores de IA y a Open Food Facts.

### 2.2 Datos de la cuenta (solo si activas la nube)

- Correo electrónico y contraseña (la contraseña se gestiona mediante el proveedor de autenticación; la app no la almacena en claro).
- Metadatos mínimos de sincronización: identificador de registro, versión del registro, marcas de tiempo y marcadores de borrado (tombstones).
- Metadatos técnicos de acceso: dirección IP y registros del servidor y del proveedor de correo, generados por la prestación del servicio.
- Contenido cifrado: comidas, medidas, rutinas, metas y perfil. Se cifran en el teléfono antes de la subida, con una clave derivada de una frase de recuperación de 24 palabras mediante Argon2id, y se cifran con XChaCha20-Poly1305. El servidor guarda solo el texto cifrado y los metadatos mínimos; no recibe la frase ni la clave.

La sincronización es **opcional**: la app funciona completa sin ella. El consentimiento se solicita por separado y de forma granular; se puede retirar en cualquier momento desde Ajustes. El texto exacto está en `consentimiento-nube.md`.

**No se sincronizan nunca:** la clave de IA ni las fotos de las comidas (salvo un opt-in explícito y separado, si se habilita).

### 2.3 Proveedores de IA

La app envía la foto o el texto que tú pides analizar directamente desde tu teléfono al proveedor que elijas (Gemini, OpenAI o Anthropic), con tu propia clave. Esos proveedores actúan como responsables independientes conforme a sus propias políticas; este responsable no recibe esas peticiones ni sus respuestas. Consultas de investigación: solo nombres de alimentos, nunca datos personales.

## 3. Base jurídica (GDPR)

| Tratamiento | Base jurídica |
| --- | --- |
| Datos de la cuenta y sincronización (cuando la activas) | Consentimiento (art. 6.1(a)) y, para los datos de salud, consentimiento explícito (art. 9.2(a)); ejecución del contrato del servicio que solicitas (art. 6.1(b)) para lo estrictamente necesario a la cuenta. |
| Metadatos técnicos y de seguridad del servidor | Interés legítimo (art. 6.1(f)) en mantener el servicio seguro y operativo; debe documentarse el test de ponderación. |
| Datos de salud en el dispositivo | No hay tratamiento por parte del responsable mientras no haya cuenta ni sincronización. |

El GDPR prohíbe tratar «data concerning health» salvo una excepción; una de ellas es el consentimiento explícito para uno o varios fines determinados (arts. 9.1 y 9.2(a)): https://gdpr-info.eu/art-9-gdpr/ . La calificación de los registros de comidas, peso y medidas como datos de salud debe confirmarla el abogado; en este borrador se tratan con el nivel de cautela de datos de salud.

El artículo 13.2(c) exige informar del derecho a retirar el consentimiento cuando el tratamiento se base en el art. 6.1(a) o 9.2(a), y el artículo 7.3 exige que retirar sea tan fácil como otorgar: https://gdpr-info.eu/art-13-gdpr/ y https://gdpr-info.eu/art-7-gdpr/ .

## 4. Destinatarios y subencargados

- Supabase: alojamiento de la base de datos, autenticación y almacenamiento, en la región `[REGION_SERVIDOR]`. Documentación de autenticación con correo y contraseña: https://supabase.com/docs/guides/auth/passwords
- Proveedor de correo transaccional: `[PROVEEDOR_CORREO]` (verificación de correo y recuperación de contraseña).
- Proveedor de hosting/subencargados adicionales que figuren en la lista de Supabase; la lista actual debe revisarse antes de publicar y se mantiene en `registro-de-tratamientos.md`.
- Proveedores de IA elegidos por ti: responsables independientes, no encargados nuestros.

No vendemos datos y no los compartimos con fines publicitarios.

## 5. Transferencias internacionales

Los datos de la cuenta se alojan en `[REGION_SERVIDOR]`. Si alguna transferencia sale del Espacio Económico Europeo, debe ampararse en una decisión de adecuación de la Comisión, en cláusulas contractuales tipo (art. 46) u otro mecanismo del capítulo V del GDPR. El artículo 13.1(f) exige informar de la transferencia, de la existencia o ausencia de decisión de adecuación y de las garantías y cómo obtener una copia: https://gdpr-info.eu/art-13-gdpr/ .

- `SCC_FIRMADOS_CON_SUPABASE`: `[SÍ/NO — adjuntar copia]`
- `DPF`: la Comisión Europea adoptó la decisión de adecuación del EU–US Data Privacy Framework el 10 de julio de 2023; según la Comisión, «personal data can flow freely from the EU to companies in the United States that participate in the Data Privacy Framework». Fuente: https://commission.europa.eu/law/law-topic/data-protection/international-dimension-data-protection/eu-us-data-transfers_en . **Pendiente de verificar:** la vigencia actual (2026) de esa decisión y si Supabase participa en el marco; no afirmar ninguna de las dos cosas hasta comprobarlo con fuente oficial.

Los proveedores de IA que elijas pueden tratar datos fuera de la UE conforme a sus propias políticas; la app los contacta directamente desde tu dispositivo.

## 6. Conservación

| Dato | Plazo previsto (a confirmar por el propietario) |
| --- | --- |
| Cuenta y registros cifrados | Mientras la cuenta esté activa; se borra con «Borrar cuenta y datos» desde la app. |
| Copias de seguridad de la base | `[PLAZO_PURGA_BACKUPS]` — deben quedar fuera del plazo de restauración y purgarse; documentar el mecanismo real del proveedor. |
| Metadatos de acceso y registros del servidor | `[PLAZO_LOGS]` |
| Registro de consentimiento | `[PLAZO_REGISTRO_CONSENTIMIENTO]` — se conserva como prueba del otorgamiento; sin datos personales adicionales. |

El artículo 13.2(a) exige indicar el plazo de conservación o, si no es posible, los criterios para determinarlo: https://gdpr-info.eu/art-13-gdpr/ .

## 7. Tus derechos (GDPR)

Tienes derecho a acceder, rectificar, suprimir y limitar el tratamiento, a oponerte y a la portabilidad (arts. 15–22), y a retirar el consentimiento en cualquier momento sin perjuicio de la licitud del tratamiento anterior (art. 7.3). Fuentes: https://gdpr-info.eu/art-7-gdpr/ y el capítulo III del Reglamento (https://eur-lex.europa.eu/eli/reg/2016/679/oj).

En la app: «Exportar todo (JSON)» y «Borrar cuenta y datos» están disponibles en Ajustes. Para ejercer cualquier otro derecho, escribe a `[CORREO_CONTACTO]`. Si no eres usuario de la nube, no tenemos tus datos: puedes ejercer tus derechos directamente en el dispositivo.

Tienes derecho a presentar una reclamación ante una autoridad de control (art. 77), en particular la de tu lugar de residencia o trabajo. Autoridad de referencia del responsable: `[AUTORIDAD_DE_CONTROL]` (a designar según el establecimiento del responsable).

**Menores:** la nube está disponible solo para mayores de 18 años. La app funciona en modo local para menores, sin cuenta. El GDPR fija 16 años como regla general, con posibilidad de bajar hasta 13 por ley nacional (art. 8): https://gdpr-info.eu/art-8-gdpr/ . El umbral de 18 años es una decisión prudente del proyecto, no una exigencia verificada de esa norma.

## 8. Decisiones automatizadas

No se toman decisiones automatizadas que produzcan efectos jurídicos o significativos. Los cálculos de calorías y rutinas son estimaciones informativas generadas a petición tuya; no son diagnósticos médicos.

## 9. California (CCPA/CPRA)

Si eres residente de California, tienes derechos a saber/acceder, eliminar, corregir, optar por no vender/compartir y limitar el uso de información personal sensible. La definición de «sensitive personal information» incluye «Personal information collected and analyzed concerning a consumer's health, sex life, or sexual orientation». Fuente: texto aprobado del reglamento de la CPPA, https://cppa.ca.gov/regulations/pdf/ccpa_updates_cyber_risk_admt_appr_text.pdf (vigencia 1 de enero de 2026 según https://cppa.ca.gov/regulations/ccpa_updates.html). El texto literal del Código Civil de California no se pudo verificar (leginfo respondió 403); el abogado debe cotejarlo antes de publicar.

Este responsable **no vende ni comparte** datos personales y no utiliza información personal sensible para fines fuera de los permitidos por la ley. Para ejercer estos derechos: `[CORREO_CONTACTO]`. Se verificará tu identidad por el correo de la cuenta. No se ofrecen incentivos económicos por datos.

Categorías que se recogen, con fines y destinatarios:

| Categoría | Ejemplos | Finalidad | Destinatarios |
| --- | --- | --- | --- |
| Identificadores | Correo, IP, id de cuenta | Autenticación, seguridad | Supabase, proveedor de correo |
| Información de salud | Comidas, calorías, medidas, rutinas, perfil | Sincronización cifrada que tú activas | Ninguno en claro; solo texto cifrado en Supabase |
| Internet/red | Logs de acceso | Seguridad | Supabase |
| Inferencias | Plan calórico, estimaciones | Mostrar la app | Solo en el dispositivo |

Retención: la indicada en la sección 6. No se vende ni comparte ninguna de estas categorías.

## 10. Washington — My Health My Data Act

Esta sección se ofrece para los consumores de Washington. La ley (capítulo 19.373 RCW) regula la recogida y compartición de «consumer health data» y exige una política de privacidad separada para datos de salud del consumidor, consentimiento separado para recoger y compartir, y una autorización separada para vender; también prohíbe geovallar cerca de centros de atención sanitaria y prevé una acción privada. Fuente oficial: https://app.leg.wa.gov/RCW/default.aspx?cite=19.373 (índice del capítulo); art. 19.373.030 (consentimiento): https://app.leg.wa.gov/RCW/default.aspx?cite=19.373.030 .

La ley define el consentimiento como «a clear affirmative act that signifies a consumer's freely given, specific, informed, opt-in, voluntary, and unambiguous agreement» y no puede obtenerse mediante «acceptance of a general or broad terms of use agreement» (RCW 19.373.010(6)): https://app.leg.wa.gov/RCW/default.aspx?cite=19.373.010 . La compartición exige «consent ... separate and distinct from the consent obtained to collect consumer health data» (RCW 19.373.030): https://app.leg.wa.gov/RCW/default.aspx?cite=19.373.030 .

**Declaración de consentimiento separado:** La activación de la sincronización en la nube y el tratamiento de tus datos de salud para esa finalidad se solicitan en una pantalla **separada** de los términos de uso y de cualquier otro consentimiento. No agrupamos ese consentimiento con otros. Puedes negarte sin perder el uso de la app en modo local y puedes retirar el consentimiento tan fácilmente como lo diste, desde Ajustes. No vendemos datos de salud del consumidor; no los compartimos con terceros para fines publicitarios; no usamos geovallado.

La política separada de datos de salud del consumidor es este documento, sección 10. Derechos de acceso, eliminación y retirada del consentimiento: `[CORREO_CONTACTO]`. **No afirmamos una exención de pequeña empresa.** La ley define «small business» por umbrales (RCW 19.373.010(28)) y la ley de sesión indica que esas empresas «must comply with this section beginning June 30, 2024» — es un plazo de cumplimiento diferido, no una exención general: https://lawfilesext.leg.wa.gov/biennium/2023-24/Htm/Bills/Session%20Laws/House/1155-S.SL.htm . La aplicación concreta a este proyecto debe confirmarla el abogado. La ley también prohíbe el geovallado a ≤2.000 pies de centros de atención sanitaria (RCW 19.373.080) y trata las infracciones como actos desleales bajo la CPA (RCW 19.373.090). **No afirmamos acciones privadas** sin verificarlo con el texto oficial.

## 11. Cambios

Cada cambio de esta política actualiza `policy_version`. La versión vigente se muestra en la app y en `[DOMINIO_POLITICAS]`. Si el cambio afecta a finalidades, destinatarios o transferencias, se pedirá consentimiento de nuevo.
