# Lista del propietario antes de abrir el servicio

> **BORRADOR — plantilla por revisar por un abogado antes de su uso.** No es asesoría legal. No afirma certificación ni cumplimiento. Ninguna casilla está marcada: todos los marcadores están pendientes.

Esta lista cubre solo lo que el propietario debe decidir o hacer antes de activar la nube. No incluye la implementación técnica (spec S32/T61–T62), que es responsabilidad del equipo de código.

## 1. Identidad y contacto

- [ ] Definir `[NOMBRE_RESPONSABLE]`: persona natural o jurídica que decide sobre la base de datos y el tratamiento (Ley 1581 art. 3(e)).
- [ ] Definir `[NIT_O_DOCUMENTO]`, `[DIRECCION]`, `[TELEFONO_CONTACTO]`.
- [ ] Definir `[CORREO_CONTACTO]` de privacidad, vigente y monitorizado.
- [ ] Decidir si se designa DPO y rellenar `[DPO_O_NO_PROCEDE]`; el GDPR art. 13.1(b) exige su contacto «where applicable».
- [ ] Decidir si el responsable está establecido en la UE; si no, valorar representante conforme al art. 27 del GDPR y elegir `[AUTORIDAD_DE_CONTROL]`.

## 2. Infraestructura y contratos

- [ ] Elegir región de Supabase `[REGION_SERVIDOR]`. Supabase documenta regiones UE: `eu-west-1` (Irlanda), `eu-west-3` (París), `eu-central-1` (Frankfurt), `eu-north-1` (Estocolmo). La propia documentación advierte que la región «Europe» general incluye Londres y Zúrich, que no son Estados miembros, y que elegir región no basta para cumplir el GDPR: https://supabase.com/docs/guides/platform/regions .
- [ ] Contratar plan que no se pause: un plan gratuito pausado puede hacer inaccesibles o eliminar datos; verificar las reglas vigentes del plan antes de decidir.
- [ ] Firmar el DPA de Supabase: https://supabase.com/legal/customer-resources/data-processing-addendum . Incluye SCCs (módulo 2, controller→processor, según Implementing Decision (EU) 2021/914) y aviso de incidente «where feasible, within forty-eight (48) hours».
- [ ] Revisar la lista de subencargados fechada: https://supabase.com/legal/customer-resources/subprocessor-list . Suscribirse a cambios y decidir objeciones.
- [ ] Elegir `[PROVEEDOR_CORREO]` para correo transaccional; el servicio por defecto de Supabase está limitado a 2 correos/hora y es «best-effort» (https://supabase.com/docs/guides/auth/passwords); verificar DPA y región del proveedor elegido.
- [ ] No transferir a sôma las certificaciones que Supabase afirma de sí misma (https://supabase.com/security); son declaraciones de Supabase, no de esta app.

## 3. Transferencias internacionales

- [ ] Confirmar la base jurídica para la región elegida y para cada subencargado.
- [ ] Verificar en 2026 la vigencia de la decisión de adecuación EU–US Data Privacy Framework (adoptada el 10 de julio de 2023 según la Comisión: https://commission.europa.eu/law/law-topic/data-protection/international-dimension-data-protection/eu-us-data-transfers_en ) y si el proveedor participa. **Pendiente**: no se ha verificado el estatus actual; no afirmar nada hasta comprobarlo.
- [ ] Si procede SCC, conservar copia firmada y registrar la referencia en `registro-de-tratamientos.md`.
- [ ] Colombia: Ley 1581 art. 26 prohíbe transferencias a países sin nivel adecuado, salvo excepciones (autorización expresa e inequívoca, ejecución del contrato con autorización, etc.); decidir con abogado la base aplicable y si hace falta declaración de conformidad de la SIC: https://www.alcaldiabogota.gov.co/sisjur/normas/Norma1.jsp?i=49981 .

## 4. RNBD (Colombia) — decisión con abogado

Hechos verificables de la SIC:

- El Decreto Único 1074 de 2015 (capítulo 26) reglamenta la información mínima del RNBD; el Decreto 090 de 18 de enero de 2018 modificó el ámbito de aplicación. Según la SIC: «Los sujetos que continúan con el deber de registrar sus bases de datos son las sociedades y entidades sin ánimo de lucro que tengan activos totales superiores a 100 mil Unidades de Valor Tributario (UVT) y las entidades de naturaleza pública». Fuente: https://www.sic.gov.co/registro-nacional-de-bases-de-datos .
- Las bases creadas después de los plazos iniciales deben inscribirse «dentro de los dos (2) meses siguientes, contados a partir de su creación» (misma fuente).
- Actualizaciones: «Dentro de los primeros diez (10) días hábiles de cada mes, a partir de la inscripción de la base de datos, cuando se realicen cambios sustanciales ... Anualmente, entre el 2 de enero y el 31 de marzo»: https://www.sic.gov.co/preguntas-frecuentes-rnbd .
- La Ley 1581 no se aplica a bases mantenidas en un ámbito exclusivamente personal o doméstico (art. 2(a)), pero al suministrarlas a terceros se requiere informar y pedir autorización y los responsables quedan sujetos a la ley.

Decisión pendiente:

- [ ] Con abogado, determinar si `[NOMBRE_RESPONSABLE]` es sociedad o persona natural, si supera 100.000 UVT de activos y si la base de la nube (ya no exclusivamente personal) debe inscribirse.
- [ ] Documentar la conclusión, con fecha y nombre de quien la emite, en este archivo. **No afirmar en la web que la app está inscrita ni exenta sin esa decisión.**

## 5. Edad

- [ ] Confirmar el enfoque 18+ para la nube: casilla de confirmación sin recoger fecha de nacimiento. La spec S32 lo adopta por prudencia frente a Ley 1581 art. 7, GDPR art. 8 (16 años, con mínimo 13 por ley nacional: https://gdpr-info.eu/art-8-gdpr/ ) y COPPA. **No se ha verificado** que 18 sea un umbral legal exigido; es una decisión del proyecto.
- [ ] Decidir qué ocurre si un menor intenta crear cuenta: bloqueo sin cuenta, sin recoger datos adicionales.
- [ ] Confirmar con abogado el tratamiento de menores en Colombia (Ley 1581 art. 7 prohíbe el tratamiento salvo datos públicos; la autorización la otorga el representante legal previo ejercicio del derecho del menor a ser escuchado: https://www.sic.gov.co/preguntas-frecuentes-pdp ).

## 6. Retención y borrado

- [ ] Fijar `[PLAZO_PURGA_BACKUPS]` real y verificable con el proveedor, y cómo se asegura que un usuario borrado no reaparece al restaurar una copia.
- [ ] Fijar `[PLAZO_LOGS]`, `[PLAZO_REGISTRO_CONSENTIMIENTO]` y `[PLAZO_SOPORTE]`.
- [ ] Verificar que «Borrar cuenta y datos» borra también el registro de consentimiento del servidor si este se subió, o documentar por qué se conserva como prueba.
- [ ] Probar el borrado con una cuenta de prueba antes de abrir.

## 7. Políticas y publicación

- [ ] Elegir `[DOMINIO_POLITICAS]` y publicar ahí las versiones fechadas de `politica-de-privacidad.md`, `politica-de-tratamiento-de-datos.md` y `consentimiento-nube.md`.
- [ ] Fijar `policy_version` (hoy `2026-12-21.1`) y verificar que coincide con la que se guarda en el registro de consentimiento.
- [ ] Sustituir **todos** los marcadores `[...]`; buscar `[` en los archivos antes de publicar.
- [ ] Añadir a la política de Colombia los campos mínimos que exige el Decreto 1074/2015 según la SIC: nombre/razón social, domicilio, dirección, correo y teléfono del responsable; derechos del titular; persona o área responsable de peticiones, consultas y reclamos; procedimiento para ejercer los derechos; fecha de entrada en vigencia; comunicación de cambios sustanciales: https://www.sic.gov.co/preguntas-frecuentes-rnbd .
- [ ] Revisión de abogado de los tres documentos y del runbook antes de abrir. Registrar nombre, fecha y alcance de la revisión.

## 8. Seguridad

- [ ] Revisión de RLS: todas las tablas con `auth.uid() = user_id`; probar con dos cuentas que A no lee ni escribe datos de B. Supabase advierte que una tabla en un schema expuesto sin RLS es legible y escribible por cualquier rol con grant: https://supabase.com/docs/guides/database/postgres/row-level-security .
- [ ] Verificar que el servidor no recibe la frase ni la clave derivada, y que las tablas no contienen texto en claro de datos de salud.
- [ ] Verificar que las claves de IA no llegan a logs ni a la base (spec S31).
- [ ] Probar el runbook con un incidente simulado y medir cuánto tarda en decidirse la notificación.

## 9. Incumplimientos verificados y pendientes

- No se ha verificado la vigencia actual (2026) de la decisión de adecuación EU–US DPF ni la participación de Supabase en ella.
- No se ha verificado un plazo colombiano concreto de reporte de incidentes ante la SIC; solo el deber general de informar (Ley 1581 art. 17(n)).
- No se han verificado los textos literales del Código Civil de California (leginfo respondió 403) ni la afirmación de que los 50 estados tienen ley de notificación de brechas.
- No se ha verificado una acción privada bajo Washington MHMDA; el capítulo 19.373.090 solo declara la aplicación de la CPA (https://app.leg.wa.gov/RCW/default.aspx?cite=19.373.090).
