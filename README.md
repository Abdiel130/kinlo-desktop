# Kinlo — escritorio

Hub de escritorio para **Windows y Linux** que conecta tu PC con tu celular
Android: control de Spotify como en el auto (me gusta, playlists, cola, búsqueda),
notificaciones, portapapeles y archivos. **Solo en tu red local y solo mientras
el celular está cerca.**

Versión actual: **0.5.0**

> Estado: esqueleto inicial. Ver el [roadmap](docs/roadmap.md).

## Por qué

- **Solo LAN:** sin servidores, cuentas ni internet. Si te vas, la PC pierde el
  acceso.
- **Presencia física:** la PC solo acepta órdenes mientras detecta tu celular por
  Bluetooth (o, si lo eliges, mientras compartan una red Wi-Fi permitida).
- **Sin credenciales en la PC:** el token de Spotify vive solo en el celular.
- **Un solo archivo:** `kinlo.exe` o `kinlo`, sin instalador ni permisos de
  administrador.

## Sistemas compatibles

| PC | Celular |
|---|---|
| Windows 10 u 11 (64 bits) | Android 12 o superior |
| Ubuntu 22.04+ o Debian 12+ (x86_64) | |

En Linux el binario viene en `kinlo-linux-x86_64.tar.gz`; al descomprimirlo ya
tiene permiso de ejecución:

```bash
tar -xzf kinlo-linux-x86_64.tar.gz
./kinlo
```

Las versiones 0.x se prueban pero todavía no se publican: la primera descarga
llegará con la 1.0.

## Repositorios

| Repo | Contenido |
|---|---|
| `kinlo-desktop` (este) | App de escritorio (Rust + Slint), protocolo y documentación |
| `kinlo-android` | App del celular (Kotlin + Jetpack Compose) |

Para tener los dos juntos:

```bash
mkdir Kinlo && cd Kinlo
git clone https://github.com/Abdiel130/kinlo-desktop.git desktop
git clone https://github.com/Abdiel130/kinlo-android.git android
```

## Desarrollo

Requisitos: [Rust](https://rustup.rs) estable (1.85 o superior). En Linux
también: `libfontconfig-dev`, `libxkbcommon-dev` y, para Bluetooth más
adelante, `libdbus-1-dev`.

```bash
cargo run              # versión de desarrollo
cargo build --release  # binario final en target/release/kinlo
```

En WSL, `./scripts/run.sh` pregunta si abrir Kinlo en Windows o en Linux, y
`./scripts/check-windows.sh` corre las revisiones en Windows. El código se queda
en WSL; en Windows hacen falta Rust, las herramientas de C++ de Visual Studio y
Git.

## Documentación

- [Arquitectura](docs/architecture.md): roles, presencia, emparejamiento y
  piezas del binario.
- [Protocolo](protocol/PROTOCOL.md): el contrato entre celular y PC.
- [Roadmap](docs/roadmap.md): fases y pendientes.

## Licencia

Copyright (C) 2026 Abdiel Chávez.

Kinlo es software libre bajo la [GNU General Public License v3.0](LICENSE)
(GPL-3.0-only): puedes usarlo, estudiarlo, modificarlo y redistribuirlo, y
cualquier versión modificada que distribuyas debe seguir siendo GPL con su código
fuente disponible. El autor conserva el copyright del proyecto; las
contribuciones se reciben bajo el [CLA](CLA.md), que permite al autor ofrecer
el proyecto también bajo otras licencias. Ver [CONTRIBUTING.md](CONTRIBUTING.md)
y, para reportar fallas de seguridad, [SECURITY.md](SECURITY.md).

La interfaz usa [Slint](https://slint.dev) bajo su licencia GPLv3.

El nombre "Kinlo" identifica a este proyecto; los forks deben usar un nombre
distinto para no confundirse con la versión oficial.
