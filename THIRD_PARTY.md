# Third-party assets

The code is MIT licensed (see `LICENSE`). The fonts in `assets/fonts` are not
covered by that licence; they keep their own.

| Font | Files | Licence | Source |
| --- | --- | --- | --- |
| Outfit | `assets/fonts/outfit` | SIL Open Font License 1.1 | https://github.com/Outfitio/Outfit-Fonts |
| JetBrains Mono Nerd Font | `assets/fonts/jetbrains-mono` | SIL Open Font License 1.1 (JetBrains Mono); Nerd Fonts patch, see source | https://github.com/ryanoasis/nerd-fonts |

TODO before publishing: copy each font's `OFL.txt` into its folder
(`assets/fonts/outfit/OFL.txt`, `assets/fonts/jetbrains-mono/OFL.txt`).

Rust dependencies keep their own licences; check them with
`cargo install cargo-deny` and `cargo deny check licenses`.
