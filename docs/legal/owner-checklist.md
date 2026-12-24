# Pendientes del responsable antes de abrir la nube

> No es asesoría legal.

## Decidido

- [x] Responsable, contacto y persona que atiende las solicitudes.
- [x] Supabase en Fráncfort, plan Free; acceso solo con Google.
- [x] Mayores de 18 años.
- [x] Conservación: hasta borrar la cuenta; registros técnicos, 1 día; correos, 1 año.

## Por hacer

- [ ] Cuando la sociedad se constituya, cambiar el responsable a su nombre, NIT y domicilio y pedir autorización nueva si hace falta. Mientras tanto responde la persona natural.
- [ ] Mantener sin facturación el proyecto de Google de la IA gratis; con facturación, cobra.
- [ ] Revisar las [condiciones de Gemini](https://ai.google.dev/gemini-api/terms): solo mayores de 18 años, y piden no enviar datos personales ni sensibles al plan gratis. Si sôma crece, pasar a un plan pago que no use los datos.
- [ ] Confirmar que la nube se ofrece primero solo en Colombia. La página lo dice, pero la app no lo comprueba.
- [ ] Firmar el [acuerdo de tratamiento de datos de Supabase](https://supabase.com/legal/customer-resources/data-processing-addendum) y guardar la copia fuera del repositorio.
- [ ] En Supabase, Authentication, Audit Logs, apagar «Write audit logs to the database». Si queda encendido, la base conserva accesos por más del plazo publicado ([documentación](https://supabase.com/docs/guides/auth/audit-logs)).
- [ ] Probar el borrado con una cuenta de prueba y comprobar que no queda nada en `auth.users`, `accounts` y `records`.
- [ ] Mantener cerrados los registros nuevos en Supabase hasta terminar esta lista.

## Preguntas para el abogado

- [ ] IA gratis: Google usa los datos del plan gratis para fines propios. ¿Basta la autorización para enviarle comidas, que pueden revelar salud?
- [ ] Alojar los datos en Alemania: ¿basta el contrato de transmisión con Supabase (Decreto 1074, art. 2.2.2.25.5.1)?
- [ ] ¿Se puede borrar la prueba de la autorización junto con la cuenta, o hay que conservarla?
- [ ] ¿Hay que inscribir la base en el Registro Nacional de Bases de Datos de la [SIC](https://www.sic.gov.co/registro-nacional-de-bases-de-datos)?
- [ ] Usuarios fuera de Colombia: ¿qué hace falta antes de admitirlos (GDPR, California, Washington)?
- [ ] Plazo y forma de reportar un incidente a la SIC.
