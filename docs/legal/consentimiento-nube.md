# Consentimiento para la sincronización en la nube

> **BORRADOR — plantilla por revisar por un abogado antes de su uso.** No es asesoría legal. No afirma certificación ni cumplimiento. `policy_version: 2026-12-21.1`.

Este documento contiene (A) el texto exacto de la pantalla de consentimiento y (B) el modelo de registro de consentimiento. Es una plantilla: la app debe mostrar los marcadores ya sustituidos y enlazar la política publicada en `[DOMINIO_POLITICAS]`.

## Principios de diseño del consentimiento

- **Separado:** pantalla propia, no agrupada con términos de uso ni con otros consentimientos. El GDPR exige que la solicitud sea «clearly distinguishable from the other matters, in an intelligible and easily accessible form, using clear and plain language» (art. 7.2): https://gdpr-info.eu/art-7-gdpr/ . Washington exige un consentimiento «separate and distinct from the consent obtained to collect consumer health data» para compartir (RCW 19.373.030): https://app.leg.wa.gov/RCW/default.aspx?cite=19.373.030 .
- **Granular:** un interruptor para la nube y otro independiente para fotos (si se habilita). Ninguno se presupone activado.
- **Desactivado por defecto:** el silencio o la inacción no es consentimiento; la regla de la CPPA dice «A consumer's silence or failure to act affirmatively does not constitute consent» (§7004 del reglamento aprobado): https://cppa.ca.gov/regulations/pdf/ccpa_updates_cyber_risk_admt_appr_text.pdf .
- **Retirada tan fácil como el otorgamiento:** art. 7.3 del GDPR, fuente citada; el mismo interruptor en Ajustes.
- **18+:** confirmación de mayoría de edad antes de crear la cuenta; la nube está cerrada a menores, que siguen en modo local.

## A. Texto exacto de la pantalla

```
Nube opcional

Tus datos siguen en tu teléfono. Puedes usar sôma completa sin cuenta.

Si activas la sincronización:

• Se suben, cifrados en tu teléfono antes de enviarlos, tus comidas,
  medidas (peso, cintura, cuello, cadera), rutinas, metas y perfil.
• El servidor guarda solo el texto cifrado y metadatos mínimos: id de
  registro, versión, fecha y marcadores de borrado.
• El servidor también guarda tu correo y metadatos técnicos de acceso
  (dirección IP y registros del servicio), necesarios para la cuenta.
• La región del servidor es [REGION_SERVIDOR].
• Finalidad: sincronizar tus datos entre tus dispositivos. No los usamos
  para publicidad ni los vendemos.
• Encargados: Supabase (alojamiento y autenticación) y [PROVEEDOR_CORREO]
  (correo de verificación y recuperación).
• Conservación: mientras la cuenta esté activa; las copias de seguridad
  se purgan en [PLAZO_PURGA_BACKUPS]. Puedes borrar tu cuenta y tus datos
  desde Ajustes en cualquier momento.
• Datos que NUNCA se sincronizan: tu clave de IA y las
  fotos de tus comidas.
• Proveedores de IA: si pides analizar una foto o un texto, tu teléfono
  los envía directamente al proveedor que elijas (Gemini, OpenAI o
  Anthropic) con tu clave. Nosotros no recibimos esa petición.

La clave que cifra tus datos se deriva de una frase de 24 palabras que
se genera en tu teléfono y NUNCA sale de él. No podemos recuperarla.

Si pierdes la frase, pierdes los datos en la nube: no hay copia de la
clave en el servidor y no podremos ayudarte a recuperarlos. Guarda la
frase en un lugar seguro antes de continuar.

Puedes retirar este consentimiento cuando quieras, desde Ajustes, con un
solo toque, y borrar cuenta y datos desde la app. Retirar el permiso no
afecta a la licitud del tratamiento anterior.

[ ] Tengo 18 años o más y confirmo que soy mayor de edad.
[ ] He leído la política de privacidad (enlace) y la política de
    tratamiento de datos (enlace) en [DOMINIO_POLITICAS].
[ ] Autorizo de forma expresa el tratamiento de mis datos de salud
    (comidas, calorías y medidas) para la sincronización cifrada, y
    entiendo que responder es facultativo: puedo usar la app sin esto.
[ ] Entiendo que la pérdida de la frase de 24 palabras implica la
    pérdida de mis datos en la nube, sin posibilidad de recuperación.

[ Activar sincronización ]      [ No, seguir en modo local ]
```

Campos adicionales, solo si se implementan, con consentimientos separados y el mismo nivel de detalle:

```
[ ] Adjuntar fotos de comidas a la sincronización (opcional; por defecto
    desactivado; las fotos nunca se suben sin este permiso).
```

Notas para la implementación:

- Los enlaces a las políticas deben apuntar a la versión `2026-12-21.1` o posterior, y la URL debe ser la misma que se guarda en el registro.
- El botón «No, seguir en modo local» debe ser igual de visible y alcanzable que «Activar sincronización»; la CPPA exige que la opción más protectora no sea más difícil: §7004, fuente citada.
- La confirmación 18+ es una casilla, no un campo de fecha de nacimiento: la app no necesita recoger la fecha para la nube. Si el responsable decide verificar la edad de otro modo, debe documentarlo (véase `owner-checklist.md`).

## B. Modelo de registro de consentimiento

Se guarda **un registro por otorgamiento y por retirada**. No contiene datos personales adicionales: ni correo, ni id de dispositivo, ni IP, ni contenido de la frase, ni dirección. El correo queda asociado a la cuenta en el sistema de autenticación, no en este registro.

```json
{
  "consent_id": "[UUID v4 generado en el dispositivo]",
  "timestamp": "2026-12-21T15:04:05Z",
  "action": "grant | withdraw",
  "policy_version": "2026-12-21.1",
  "app_version": "0.4.10",
  "scope": ["cloud_sync", "health_data", "cloud_photos"],
  "age_confirmed_18_plus": true,
  "policy_url": "[DOMINIO_POLITICAS]"
}
```

| Campo | Regla |
| --- | --- |
| `consent_id` | UUID v4, estable e inmutable. Se envía al servidor como metadato mínimo; no se deriva de datos personales. |
| `timestamp` | ISO 8601 UTC, generado en el dispositivo. |
| `action` | `grant` o `withdraw`. Cada retirada genera un registro nuevo; nunca se sobreescribe el otorgamiento. |
| `policy_version` | Cadena compartida con los documentos de `docs/legal/`; ver `README.md`. |
| `app_version` | Versión de la app tal como la reporta `package_info`. |
| `scope` | Lista cerrada de ámbitos consentidos; `cloud_photos` solo si se otorgó ese permiso separado. |
| `age_confirmed_18_plus` | Booleano de la confirmación; **no** se guarda fecha de nacimiento. |
| `policy_url` | URL pública de la política vigente en el momento del consentimiento. |

**Conservación:** `[PLAZO_REGISTRO_CONSENTIMIENTO]`. El registro sirve para demostrar el consentimiento (GDPR art. 7.1: «the controller shall be able to demonstrate that the data subject has consented»; art. 12 parágrafo y art. 17(b) de la Ley 1581 de 2012 para conservar la prueba de la autorización). Fuentes: https://gdpr-info.eu/art-7-gdpr/ y https://www.alcaldiabogota.gov.co/sisjur/normas/Norma1.jsp?i=49981 .

**sincronización del registro:** si el registro se sube al servidor, viaja como metadato; no debe incluir la frase ni los datos cifrados. Si se guarda solo en el dispositivo, debe sobrevivir a la retirada y al borrado de datos — el propietario decide dónde se conserva y por cuánto tiempo.
