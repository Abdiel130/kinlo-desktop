# Changelog

Todos los cambios notables en este proyecto serán documentados en este archivo.

El formato está basado en [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/),
y este proyecto se adhiere a [Semantic Versioning](https://semver.org/lang/es/).

## [Unreleased]

## [0.0.1] - 2026-12-02

Primera versión de Kinlo para escritorio: la base sobre la que se construirá
el hub que conecta tu PC con Windows o Linux con tu celular Android, solo en
tu red local y solo mientras el celular está cerca. Por ahora es una ventana
que espera a tu celular; ya quedaron definidos la arquitectura, el protocolo
entre los dos dispositivos y el plan de trabajo. Es software libre bajo la
GPL v3 y está listo para recibir aportes.

### Added
- **Ventana de Kinlo**: un solo ejecutable para Windows y Linux, sin
  instalador ni permisos de administrador, que muestra que está buscando tu
  celular cerca.
- **Arquitectura y protocolo documentados**: cómo se emparejan la PC y el
  celular, cómo se comprueba que el celular está cerca y qué se dicen entre
  ellos, con el token de Spotify viviendo solo en el celular.
- **Roadmap**: las fases del proyecto, desde las pruebas de red y Bluetooth
  hasta el control completo de Spotify y el hub de notificaciones,
  portapapeles y archivos.
- **Guías de comunidad**: guía para contribuir, acuerdo de contribución
  (CLA), código de conducta y política de seguridad con reportes privados por
  GitHub.
- **Pruebas automáticas**: cada cambio se revisa con formato, lint y pruebas
  en Windows y Linux.
- **Releases desde la 1.0**: al etiquetar una versión se verifica, se prueba
  y se compila para Windows y Linux; las versiones 0.x no se publican, y a
  partir de la 1.0 se publican solas con sus sumas de verificación y estas
  notas.

