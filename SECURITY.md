# Seguridad

Kinlo conecta tu celular con tus PCs y les da acceso a tu música,
notificaciones, portapapeles y archivos, así que tomamos en serio cualquier
falla de seguridad.

## Reportar una vulnerabilidad

**No abras un issue público.** Repórtala por el
[reporte privado de GitHub](https://github.com/Abdiel130/kinlo-desktop/security/advisories/new),
que solo ve el mantenedor.

Incluye la versión (la que muestra la ventana *Acerca de*), el sistema
operativo de la PC, los pasos para reproducirlo y el impacto que ves. Si la
falla está en el protocolo, afecta a las dos apps: repórtala en cualquiera de
los dos repositorios. Recibirás respuesta en un plazo de 7 días.

## Versiones soportadas

Mientras el proyecto esté en `0.x`, solo la última versión recibe correcciones.

## Qué nos interesa especialmente

- Cualquier forma de controlar el celular o la PC sin estar emparejado, o sin
  que el celular esté presente (Bluetooth o Wi-Fi permitida).
- Tráfico que salga de la red local, o que viaje sin cifrar dentro de ella.
- El token de Spotify, llaves de emparejamiento o contenido de notificaciones y
  portapapeles que terminen fuera del celular, en logs o en texto plano.
- Repetición o falsificación del anuncio de presencia por BLE.
- Fallas del protocolo ([PROTOCOL.md](https://github.com/Abdiel130/kinlo-desktop/blob/main/protocol/PROTOCOL.md))
  que permitan suplantar a un dispositivo emparejado.
