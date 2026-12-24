# Pendientes del responsable antes de abrir la nube

> No es asesoría legal.

## Decidido

- [x] Responsable, contacto y persona que atiende las solicitudes.
- [x] Supabase en Fráncfort, plan Free; acceso solo con Google.
- [x] Mayores de 18 años.
- [x] Solo Colombia: el servidor comprueba el país por IP al crear la nube y en la IA gratis. No detecta VPN ni bloquea el APK de GitHub.
- [x] Acuerdo de tratamiento de datos de Supabase firmado; guardar la copia fuera del repositorio.
- [x] Conservación: hasta borrar la cuenta; registros técnicos, 1 día; correos, 1 año.

## Por hacer

- [ ] Cuando la sociedad se constituya, cambiar el responsable a su nombre, NIT y domicilio y pedir autorización nueva si hace falta. Mientras tanto responde la persona natural.
- [ ] No reabrir la IA gratis sin facturación en Gemini: el plan gratis prohíbe enviar datos sensibles. Hoy solo la conserva el responsable, con sus propios datos.
- [ ] En Supabase, Authentication, Audit Logs, apagar «Write audit logs to the database». Si queda encendido, la base conserva accesos por más del plazo publicado ([documentación](https://supabase.com/docs/guides/auth/audit-logs)).
- [ ] Probar el borrado con una cuenta de prueba y comprobar que no queda nada en `auth.users`, `accounts` y `records`.
- [ ] Mantener cerrados los registros nuevos en Supabase hasta terminar esta lista.

## Preguntas para el abogado

- [ ] Alojar los datos en Alemania: ¿basta el contrato de transmisión con Supabase (Decreto 1074, art. 2.2.2.25.5.1)?
- [ ] ¿Se puede borrar la prueba de la autorización junto con la cuenta, o hay que conservarla?
- [ ] Usuarios fuera de Colombia: ¿qué hace falta antes de admitirlos (GDPR, California, Washington)?
- [ ] Plazo y forma de reportar un incidente a la SIC.
