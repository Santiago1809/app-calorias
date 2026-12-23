# Runbook de incidentes de seguridad

> **BORRADOR — plantilla por revisar por un abogado antes de su uso.** No es asesoría legal. No afirma certificación ni cumplimiento. Las plantillas de la sección 7 se rellenan en cada incidente.

Objetivo: detectar, contener y documentar un incidente, y decidir con criterio —no por reflejo— cuándo notificar. Los plazos y umbrales dependen de la jurisdicción y de los hechos; el abogado debe validar este procedimiento antes de abrir el servicio.

## 0. Antes de que ocurra

- Dueño del incidente: el responsable indicado en la [política publicada](../../landing/src/pages/privacidad.astro).
- Contacto del encargado: Supabase (según el DPA, notifica «without undue delay, and where feasible, within forty-eight (48) hours»: https://supabase.com/legal/customer-resources/data-processing-addendum).
- Autoridades: SIC (Colombia). Si hubiera usuarios fuera de Colombia: autoridad de control de la UE, fiscalía estatal de California y fiscalía general de Washington si procede.
- Bitácora de incidentes: en un lugar privado, fuera del repositorio. **Nunca** registrar datos de comidas ni claves en la bitácora.

## 1. Detección

Fuentes típicas: aviso del proveedor, alertas de acceso, queja del usuario, error de la app, auditoría de RLS. Registra:

- `detected_at` (UTC) y `became_aware_at` (UTC). El plazo de 72 h se cuenta desde que el responsable «ha tenido conocimiento» del incidente; documenta cuándo ocurrió eso exactamente.
- Qué sistema, qué tablas, qué cuenta(s), qué franja horaria.
- Si los datos afectados estaban cifrados en el dispositivo con una clave que el servidor nunca tuvo: anótalo. El GDPR art. 34.3(a) excluye la comunicación al interesado cuando las medidas de protección, «in particular those that render the personal data unintelligible to any person who is not authorised to access it, such as encryption», se aplicaron a los datos afectados: https://gdpr-info.eu/art-34-gdpr/ . La calificación concreta la decide el abogado.

## 2. Triage (primeras horas)

Clasifica en una de estas categorías:

| Categoría | Criterio | Acción inmediata |
| --- | --- | --- |
| A — sin riesgo | Fallo sin acceso a datos; datos cifrados sin clave; metadatos sin identificadores útiles | Documentar; no notificar, con justificación escrita. |
| B — riesgo | Exposición de correo, IP o metadatos de cuenta; acceso no autorizado probable | Contener, preservar evidencia, valorar notificación a autoridad. |
| C — alto riesgo | Datos de salud en claro, o posibilidad de acceso a la frase/clave, o borrado/alteración masiva | Contener, notificar a autoridad y valorar comunicación a usuarios. |

Contención: rotar credenciales del proyecto, revocar sesiones, revisar políticas RLS, cerrar el vector, conservar logs. **No destruir evidencia**: no borrar tablas ni logs hasta documentar.

## 3. GDPR — autoridad (72 h)

El artículo 33.1 establece: «In the case of a personal data breach, the controller shall without undue delay and, where feasible, not later than 72 hours after having become aware of it, notify the personal data breach to the supervisory authority ... unless the personal data breach is unlikely to result in a risk to the rights and freedoms of natural persons», y añade que si la notificación se hace fuera de plazo debe ir acompañada de las razones del retraso. Fuente: https://gdpr-info.eu/art-33-gdpr/ .

Si el responsable no está establecido en la UE, debe designar representante conforme al art. 27 y notificar a la autoridad competente, que debe confirmarse con abogado. La notificación debe contener, como mínimo (art. 33.3):

1. Naturaleza del incidente, categorías y número aproximado de interesados y de registros.
2. Nombre y contacto del DPO o punto de contacto.
3. Consecuencias probables.
4. Medidas tomadas o propuestas, incluidas las de mitigación.

Si no se dispone de toda la información a la vez, se puede entregar por fases «without undue further delay» (art. 33.5 permite además documentar cualquier brecha). Guarda copia de la notificación y del acuse.

## 4. GDPR — comunicación a los usuarios

El artículo 34.1 exige comunicar al interesado «without undue delay» cuando el incidente «is likely to result in a high risk to the rights and freedoms of natural persons», en lenguaje claro y con la información del art. 33.3(b)–(d). Fuente: https://gdpr-info.eu/art-34-gdpr/ .

No se requiere comunicación si se cumple alguna de las excepciones del art. 34.3: medidas de protección que hagan los datos ininteligibles (en particular cifrado), medidas posteriores que eliminen el riesgo, o esfuerzo desproporcionado (en este caso, comunicación pública equivalente). Documenta cuál se aplica y por qué.

## 5. Colombia

La Ley 1581 de 2012 impone al responsable el deber de «Informar a la autoridad de protección de datos cuando se presenten violaciones a los códigos de seguridad y existan riesgos en la administración de la información de los Titulares» (art. 17(n)); el encargado tiene deber equivalente (art. 18(k)). Fuente: https://www.alcaldiabogota.gov.co/sisjur/normas/Norma1.jsp?i=49981 .

**No se ha verificado** un plazo legal colombiano concreto ni un procedimiento obligatorio de reporte de incidentes ante la SIC distinto de ese deber general. No escribir «72 h» para Colombia. Antes de publicar, confirmar con abogado si aplica algún lineamiento de la SIC y con qué plazo; la referencia general de la SIC es https://www.sic.gov.co/informacion-sobre-la-proteccion-de-datos-personales .

Registro interno obligatorio: fecha, hechos, efecto, datos afectados, medida correctiva y decisión de notificar o no — con la misma disciplina que exige el art. 33.5 del GDPR.

## 6. Estados Unidos

- **California:** notificación a residentes conforme a las leyes de notificación de brechas de California; determinar si hay «personal information» afectada y aplicar el umbral y la forma legal vigentes. No se ha verificado el texto estatutario durante esta redacción (leginfo respondió 403); el abogado debe cotejarlo.
- **Washington My Health My Data Act:** cualquier violación que afecte a «consumer health data» debe analizarse bajo el capítulo 19.373 RCW, además de la ley de notificación general. Fuente del capítulo: https://app.leg.wa.gov/RCW/default.aspx?cite=19.373 . No se ha verificado un plazo propio de notificación en ese capítulo.
- **Otros estados:** **no afirmar** «los 50 estados tienen ley de notificación» sin fuente oficial verificada; la página de NCSL no fue accesible durante la investigación. Tratar cada estado donde haya usuarios como una consulta legal separada.

Regla práctica: si hay duda sobre si notificar, escalar al abogado con el expediente completo. No notificar de más con datos inventados; no notificar de menos por comodidad.

## 7. Plantillas

### 7.1 Notificación interna (dueño → equipo)

```
Asunto: INCIDENTE [ID] — contención en curso

Detectado: [fecha UTC]
Conocimiento del responsable: [fecha UTC]
Sistemas afectados: [servicio / tablas / región]
Datos afectados: [categorías; indicar si iban cifrados en el dispositivo]
Número aproximado de cuentas: [N]
Acceso confirmado: [sí / no / en investigación]
Acciones de contención ya tomadas: [lista]
Próxima decisión: [notificar autoridad / comunicar usuarios / documentar y cerrar]
Responsable de la decisión: [nombre]
```

### 7.2 Notificación a la autoridad (GDPR art. 33)

```
Notificación de violación de datos personales — [ID]

Responsable: [NOMBRE_RESPONSABLE]
Contacto: [CORREO_CONTACTO]
Fecha y hora de conocimiento: [UTC]
Naturaleza del incidente: [descripción factual]
Categorías de interesados: [..]
Número aproximado de interesados: [..]
Categorías y número aproximado de registros: [..]
Consecuencias probables: [..]
Datos cifrados en el dispositivo con clave no disponible para el servidor: [sí/no]
Medidas tomadas: [..]
Medidas propuestas de mitigación: [..]
Información pendiente y fecha prevista de entrega: [..]
Firmado: [..]
```

### 7.3 Comunicación al usuario (GDPR art. 34)

```
Asunto: Aviso de seguridad de sôma

Hemos detectado un incidente de seguridad el [fecha]. Afectó a [descripción
en lenguaje claro: qué datos, qué cuentas].

Qué pasó: [..]
Qué datos se vieron afectados: [..]
Qué consecuencias puede tener: [..]
Qué hemos hecho: [..]
Qué puedes hacer tú: [revisar la cuenta de Google, la frase de recuperación, etc.]
Contacto para preguntas: [CORREO_CONTACTO]

No te pediremos tu frase de recuperación ni tu clave de IA por correo.
```

### 7.4 Cierre

```
Incidente [ID] — cerrado el [fecha UTC]
Decisión de notificación: [autoridad / usuarios / ninguna, con justificación]
Documentos conservados: [bitácora, notificación, acuse, comunicación]
Acciones correctivas: [lista con responsable y fecha]
Pendiente: [..]
```
