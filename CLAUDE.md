# Estándares de código — Kinlo (escritorio)

Reglas para cualquier persona o agente que escriba código en este repositorio. El
contexto está en [README.md](README.md), [docs/architecture.md](docs/architecture.md)
y [protocol/PROTOCOL.md](protocol/PROTOCOL.md). Toda pantalla sigue la identidad
visual de [docs/design.md](docs/design.md), compartida con `kinlo-android`.

Principio rector: **antes de crear algo, busca lo que ya existe.**

## 1. Reglas que no se negocian

1. **Nada sale de la red local.** Ningún módulo habla con internet, salvo las
   portadas del CDN de Spotify que se muestran en la UI.
2. **La PC nunca guarda ni pide credenciales de Spotify.**
3. **Sin presencia válida, no hay sesión.** Todo acceso al celular pasa por el
   módulo de presencia.
4. **El protocolo manda.** Un mensaje nuevo se documenta primero en
   `protocol/PROTOCOL.md` y después se implementa, aquí y en `kinlo-android`.
5. **Un solo binario.** Nada de archivos auxiliares obligatorios junto al
   ejecutable; los recursos se embeben.
6. **Cero texto visible en Rust.** Los textos van en los `.slint` con `@tr(...)`.

## 2. Estilo de Rust

- `cargo fmt` y `cargo clippy --all-targets -- -D warnings` sin advertencias.
- Nada de `unwrap()` ni `expect()` fuera de `main`, `build.rs` y las pruebas.
  Los errores se propagan con `?` y tipos propios (`thiserror`).
- Asíncrono con `tokio`. La UI de Slint nunca se bloquea: el trabajo pesado va
  en tareas y se devuelve con `slint::invoke_from_event_loop`.
- Módulos pequeños por dominio: `transport`, `presence`, `discovery`, `media`,
  `ipc`, `ui`.
- Comentarios y documentación en español; identificadores en inglés.
- Cabecera SPDX en cada `.rs` y `.slint`: `// SPDX-License-Identifier: GPL-3.0-only` +
  `// Copyright (C) 2026 Abdiel Chávez`. El proyecto es GPL-3.0-only con [CLA](CLA.md).

## 3. Antes de dar algo por terminado

```bash
./scripts/check.sh
```

Corre formato, clippy, pruebas y la sintaxis de los scripts: lo mismo que CI en
cada PR. En Linux también pasa clippy sobre el código de Windows (requiere
`rustup target add x86_64-pc-windows-msvc`); las pruebas de Windows corren
en su runner de CI o, desde WSL, con `./scripts/check-windows.sh`. Nunca se
silencia `dead_code` en una plataforma sin darle ahí el equivalente real.

- Kinlo se entrega en **Linux y Windows**, y debe funcionar igual de bien en
  los dos. Todo lo que toque red, archivos o procesos se piensa para ambos: por
  ejemplo, Windows descarta lo no leído al recibir un RST de TCP y Linux no.
  Que pase en Linux no basta si el cambio depende del sistema.
- `./up-version.sh` cambia `Cargo.lock` y al terminar vuelve a correr
  `./scripts/check.sh`. No se hace commit ni tag si falla.

## 4. Registro de cambios

Todo cambio que se pueda **notar usando la app** se anota en
[CHANGELOG.md](CHANGELOG.md) bajo `## [Unreleased]`. Al publicar una versión se
ejecuta `./up-version.sh`, que mueve `Cargo.toml`, el README y el CHANGELOG
juntos.
