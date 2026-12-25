<!-- markdownlint-disable MD013 -->

# Identity rules

Read these before writing any user-facing text, CLI output, or tool result wording.
Where the theme may and may not appear is set for every room in the [Theme rules](https://github.com/vixygrey/muniment/blob/main/.assets/BRAND.md#theme-rules) of the estate's master guide, and the stricter rules below add to them.
Malefica shares them with Hexward, from each project's identity decision: Malefica's [identity](decisions/identity.md) and Hexward's [identity](https://github.com/vixygrey/hexward-mcp/blob/main/docs/decisions/identity.md).
Hexward's `docs/identity-rules.md` carries the same rule text, so change them in both repositories together.

1. Identifiers stay plain. Package, crate, executable, file, and directory names, configuration keys, environment variables, tool names, JSON fields, and error codes use the project name or a plain word, never a themed word.
2. Model-facing text stays plain. Tool names, tool descriptions, input schemas, tool results, resource contents, and hook messages contain no themed word.
3. Plain command names are primary. Help text, shell completions, and documents lead with the plain name, and a themed name is only an alias that works the same way.
4. Install and setup instructions use only the plain command name, because people copy them from registries and host documentation.
5. Commands that other programs call have no themed alias.
6. Labels are plain. Use the GitHub default name where one exists, so `good first issue` and `help wanted` keep working.
7. Text that asks a person to act is plain in every voice. Errors, approval prompts, and safety notices contain no themed word. A glyph may stay when it has an ASCII fallback and states nothing the text does not also state. A label on a value the person reads, not follows, may keep its themed name, as Hexward's true name does.
8. The theme lives where a person is informed rather than asked: status, feeds, recaps, idle messages, document titles, issue template names, and release names.
9. Every themed word has a plain meaning, shown near its first use on a page.
10. A themed word has one meaning across both projects, or appears in only one of them.
11. The theme never makes light of real people who were persecuted, tortured, or executed.
