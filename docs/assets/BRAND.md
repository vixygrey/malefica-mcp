<!-- markdownlint-disable MD013 -->

# Malefica brand guide

Malefica is a room in **the estate**, the shared visual theme across [vixygrey](https://github.com/vixygrey)'s repositories.
Each project has its own glyph, room, and motif.
All of them share one palette, one type system, and one voice.

## Identity

| | |
| --- | --- |
| **Name** | Malefica |
| **Room** | *the tribunal* |
| **Glyph** | ⚖️ |
| **Hook** | Proof, not testimony. Agents testify. Malefica observes. |

**Motif.** A set of scales in front of the moon, weighing a blossom petal against a crimson gem, which is the ⚖️ mark from [ADR-0005](../decisions/0005-identity.md).

**Why.** The tribunal is the room where evidence is weighed, as Malefica weighs what it observed rather than what an agent claims.

## Assets

The artwork lives in `docs/assets/`.

| File | Size | Use |
| --- | --- | --- |
| `malefica-masthead.png` | 2400×600 (4:1, 2× density) | Top of the README |
| `malefica-social-preview.png` | 1280×640 (2:1) | Repository settings, social preview |
| `malefica-masthead.svg`, `malefica-social-preview.svg` | Sources | Editable artwork |

Render the sources with `rsvg-convert -w 2400 -h 600 docs/assets/malefica-masthead.svg -o docs/assets/malefica-masthead.png` and `rsvg-convert -w 1280 -h 640 docs/assets/malefica-social-preview.svg -o docs/assets/malefica-social-preview.png`, with Liberation Serif and Liberation Sans installed.
Use the PNGs, not the SVGs, in READMEs, because SVG text depends on the viewer's installed fonts.

## Voice

- The GitHub description starts with the glyph, then the hook, then a plain sentence saying what the project is.
- Keep it dry and witty rather than edgy: "unholy by night," not horror.
- The theme never hides technical facts. Commands, APIs, errors, and machine-readable output stay plain.
- Malefica's lexicon, taglines, and two registers live in [ADR-0005](../decisions/0005-identity.md), and the [identity rules](../../AGENTS.md#identity-rules) decide where the theme may appear.
- Errors, refusals, prompts, safety notices, and everything a model reads stay plain.
- The theme never makes light of real people who were persecuted, tortured, or executed.

## Palette

| Role | Name | Hex |
| --- | --- | --- |
| Sky, top | Nightshade | `#14060B` |
| Sky, bottom | Wine | `#3D0716` |
| Silhouettes and ground | Ink | `#0B0306` |
| Accent: lit windows, rules, glows | Crimson | `#C2185B` |
| Petals and subtitles | Blossom | `#F4B6C2` |
| Titles, moon, candles | Bone | `#F6ECE4` |
| Body and tagline text | Mist | `#D9C3C8` |

The background is always a vertical gradient from Nightshade to Wine.
Crimson is the only saturated color, so keep it to small accents.
Blossom petals drift across every piece in small numbers: five or six, never a flurry.
The full terminal palette, with syntax and status colors, is Estate in [Hallow's `theme/palette.json`](https://github.com/vixygrey/hallow/blob/main/theme/palette.json).

## Typography

| Element | Typeface | Style |
| --- | --- | --- |
| Project name | Liberation Serif (fallback: Georgia, serif) | Regular, slight letter-spacing, Bone |
| Room title | Liberation Serif | Italic, wide letter-spacing, Blossom, lowercase |
| Tagline | Liberation Sans (fallback: sans-serif) | Regular, Mist |

A thin Crimson rule separates the room title from the tagline.

## Layout

- Text block on the left, motif on the right, ground band along the bottom in Ink.
- Keep the name and motif clear of the outer 40 px, because social previews get cropped at the edges in some places.
- One motif per project. Don't borrow another room's motif.

## Don't

- Add new colors, gradients, or drop shadows.
- Use emoji inside SVG text, because it can render as an empty box on GitHub. Draw a petal instead.
- Use real logos, characters, or other people's artwork in estate pieces.
- Stretch the masthead to fit a 2:1 slot; use the social preview there instead.
