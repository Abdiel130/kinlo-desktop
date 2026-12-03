## Qué cambia

<!-- Describe el cambio y por qué. Enlaza el issue si existe: "Cierra #123". -->

## Cómo se probó

- [ ] `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
- [ ] Probado a mano en Windows
- [ ] Probado a mano en Linux

## Lista

- [ ] Firmé el [CLA](../CLA.md) (el bot de CLA Assistant lo pide en el primer PR).
- [ ] Si cambia el protocolo, primero se documentó en `protocol/PROTOCOL.md`.
- [ ] Nada sale de la red local ni se guardan credenciales de Spotify en la PC.
- [ ] Agregué la entrada en `CHANGELOG.md` bajo `## [Unreleased]` si el cambio lo nota el usuario.
- [ ] Los archivos nuevos llevan la cabecera SPDX.
