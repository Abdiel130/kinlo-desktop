# Cómo contribuir a Kinlo (escritorio)

¡Gracias por querer ayudar! Toda aportación cuenta: reportar errores, proponer
ideas, mejorar la documentación o enviar código.

## Antes de empezar

- Para cambios grandes (una función nueva, un mensaje nuevo del protocolo) abre
  primero un issue para acordar el enfoque. Revisa el [roadmap](docs/roadmap.md).
- Para integrar un PR necesitas firmar el [CLA](CLA.md). En tu primer PR el bot
  de CLA Assistant te deja un enlace: entras con tu cuenta de GitHub y aceptas.
  Se firma una sola vez.
- Sigue el [código de conducta](CODE_OF_CONDUCT.md).
- Las fallas de seguridad **no** van en issues: sigue [SECURITY.md](SECURITY.md).

## Preparar el entorno

Requisitos: [Rust](https://rustup.rs) estable (1.85 o superior). En Linux
también: `libfontconfig-dev` y `libxkbcommon-dev`.

```sh
git clone https://github.com/<tu-usuario>/kinlo-desktop.git
cd kinlo-desktop
cargo run
./scripts/check.sh
```

Desde WSL puedes usar `./scripts/run.sh` para elegir entre Windows y Linux, y
`./scripts/check-windows.sh` para correr las revisiones en Windows.

## Convenciones

- **Estándares de código**: [CLAUDE.md](CLAUDE.md) es la referencia obligatoria
  (reglas que no se negocian, estilo de Rust). Aplica igual a personas y
  agentes.
- **Idioma**: documentación, comentarios, textos de la app y commits en
  español. Identificadores en inglés.
- **Formato**: `cargo fmt` y `cargo clippy --all-targets -- -D warnings` sin
  advertencias.
- **Cabecera** en cada archivo `.rs` o `.slint` nuevo:

  ```rust
  // SPDX-License-Identifier: GPL-3.0-only
  // Copyright (C) 2026 Abdiel Chávez
  ```

- **Protocolo**: un mensaje nuevo se documenta primero en
  [protocol/PROTOCOL.md](protocol/PROTOCOL.md) y después se implementa aquí y
  en `kinlo-android`.
- **Pruebas**: todo cambio de comportamiento lleva prueba.
- **Commits**: [Conventional Commits](https://www.conventionalcommits.org/es/) en
  español y con el asunto en minúsculas: `feat: …`, `fix(presencia): …`, `docs: …`.
- **Changelog**: si el usuario nota el cambio, agrega una entrada en
  `CHANGELOG.md` bajo `## [Unreleased]`. La versión la sube el mantenedor con
  `./up-version.sh`.

## Flujo de un PR

1. Haz fork y crea una rama desde `main` (`feature/<nombre>`).
2. Haz tus cambios con pruebas.
3. `./scripts/check.sh`: las mismas revisiones que corre CI en el PR.
4. Abre el PR llenando la plantilla.
5. CI (Linux y Windows) y el CLA deben quedar en verde.

## Publicar una versión (mantenedor)

1. `./up-version.sh` y commit.
2. Tag `vX.Y.Z` y push del tag: el workflow *Release* revisa que el tag
   coincida con `Cargo.toml` y con el CHANGELOG, pasa formato, clippy y
   pruebas en Linux y Windows, compila y crea el release con las notas del
   CHANGELOG.

Las versiones `0.x` todavía no son estables: el workflow las verifica y compila,
pero no publica nada. El release se crea a partir de la `1.0.0`.

Lo que se publica:

| Archivo | Para |
|---|---|
| `kinlo-windows-x86_64.exe` | Windows 10 u 11 |
| `kinlo-linux-x86_64.tar.gz` | Ubuntu 22.04+ y Debian 12+; se compila en Ubuntu 22.04 para no exigir una glibc más nueva |
| `checksums.txt` | Sumas SHA-256 de los anteriores |

## Licencia de tus aportes

El proyecto se distribuye bajo GPL-3.0-only. Al firmar el CLA conservas el
copyright de tu aporte y otorgas al titular del proyecto una licencia que le
permite distribuirlo también bajo otras licencias.
