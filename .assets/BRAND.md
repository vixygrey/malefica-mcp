<!-- markdownlint-disable MD013 -->

# Malefica brand guide

Malefica is a room in **the estate**, the shared visual theme across [vixygrey](https://github.com/vixygrey)'s repositories.
Each project has its own glyph, room, and motif.
All of them share one palette, one type system, and one voice, set in the estate's [master guide](https://github.com/vixygrey/muniment/blob/main/.assets/BRAND.md).

## Identity

| | |
| --- | --- |
| **Name** | Malefica |
| **Room** | *the inquest* |
| **Glyph** | ⚖️ |
| **Hook** | Proof, not testimony. Agents testify. Malefica observes. |

**Motif.** A set of scales in front of the moon, weighing a blossom petal against a leaf-green gem, which is the ⚖️ mark from [identity](../docs/decisions/identity.md).

**Why.** The inquest is the room where evidence is weighed, as Malefica weighs what it observed rather than what an agent claims.

## Assets

The artwork lives in `.assets/`.

| File | Size | Use |
| --- | --- | --- |
| `malefica-masthead.png` | 2400×600 (4:1, 2× density) | Top of the README |
| `malefica-social-preview.png` | 1280×640 (2:1) | Repository settings, social preview |
| `malefica-masthead.svg`, `malefica-social-preview.svg` | Sources | What `frame` draws |

[Gildframe](https://github.com/vixygrey/gildframe) draws them with `gildframe frame --motif malefica-mcp`.
Redraw them, from the repository's root, with:

```sh
gildframe frame --motif malefica-mcp --name Malefica --room "the inquest" --tagline "Proof, not testimony. Agents testify. Malefica observes." > .assets/malefica-masthead.svg
gildframe frame --motif malefica-mcp --name Malefica --room "the inquest" --tagline "Proof, not testimony. Agents testify. Malefica observes." --png > .assets/malefica-masthead.png
gildframe frame --size social --motif malefica-mcp --name Malefica --room "the inquest" --tagline "Proof, not testimony. Agents testify. Malefica observes." > .assets/malefica-social-preview.svg
gildframe frame --size social --motif malefica-mcp --name Malefica --room "the inquest" --tagline "Proof, not testimony. Agents testify. Malefica observes." --png > .assets/malefica-social-preview.png
```

Use the PNGs, not the SVGs, in READMEs, because SVG text depends on the viewer's installed fonts.

The palette, typography, and layout rules live only in the master guide.
Don't copy them here, so they can't drift.

## Voice

- The GitHub description starts with the glyph, then the hook, then a plain sentence saying what the project is.
- Keep it dry and witty rather than edgy: "unholy by night," not horror.
- The theme never hides technical facts. Commands, APIs, errors, and machine-readable output stay plain.
- Malefica's lexicon, taglines, and two registers live in [docs/design/identity.md](../docs/design/identity.md#identity), under [identity](../docs/decisions/identity.md). The master guide's [Theme rules](https://github.com/vixygrey/muniment/blob/main/.assets/BRAND.md#theme-rules) and Malefica's stricter [identity rules](../docs/identity-rules.md) decide where the theme may appear.
- Errors, refusals, prompts, safety notices, and everything a model reads stay plain.
- The theme never makes light of real people who were persecuted, tortured, or executed.
