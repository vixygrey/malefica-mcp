<!-- markdownlint-disable MD013 -->

# The evidence record format

This page specifies, byte for byte, how evidence record entries are encoded and hashed, so that anyone can check a record or an evidence slice without Malefica.
[ADR-0002](decisions/0002-evidence-record.md) decides what the record holds and why. This page adds the encoding that the decision leaves open, and does not change the decision.
In reader-facing text the record is the Dossier.

Later changes add the entry kinds and their fields here as they are built.

## Canonical JSON

Every encoding below is canonical JSON as [RFC 8785](https://www.rfc-editor.org/rfc/rfc8785) defines it, the JSON Canonicalization Scheme.
It writes object keys sorted by their UTF-16 code units, with no whitespace, and with one fixed spelling for each string and number.

Canonical JSON writes every number as an IEEE 754 double.
Two integers above 2^53 can therefore share one spelling (9007199254740993 is written as 9007199254740992), and so can two decimals.
So that every value has exactly one spelling, record values hold no fractional or exponent numbers, and every integer lies between -9007199254740991 and 9007199254740991.
Malefica refuses to write any other number, and refuses to read one.

## Lines

The record is a JSON Lines file: one entry per line, each line ending in a newline.
Each line is the canonical JSON of one entry, and nothing else.
A line in any other form, with extra whitespace, other key order, or another spelling of a string or number, is refused, so each entry has exactly one byte form.

An entry has four keys:

| Key      | Value                                                                             |
| :------- | :-------------------------------------------------------------------------------- |
| `seq`    | The entry's sequence number: 0 for the first entry, then one more for each entry. |
| `prev`   | The previous entry's `hash`, or `null` for entry 0.                               |
| `hash`   | The entry's hash, defined below.                                                  |
| `fields` | An object from each field name to the field.                                      |

A field is one of two objects:

- **Disclosed:** `{"salt": "<salt>", "value": <value>}`. The local record discloses every field.
- **Hidden:** `{"digest": "<digest>"}`. An evidence slice hides the fields it does not disclose ([ADR-0003](decisions/0003-evidence-slices.md)).

Salts are 32 lowercase hexadecimal characters: 128 random bits, drawn fresh for every field of every entry.
Digests and hashes are 64 lowercase hexadecimal characters: a SHA-256.

## Field names

A field name is lowercase ASCII letters, digits, and `_`, starting with a letter.
A list is stored one item per field, named by the item's position after a dot, with no leading zeros: `tested_start.0`, `tested_start.1`, and so on.

Items are named by position, never by their content, because a hidden field still shows its name.
A path used as a name would leak the path of a file that a slice hides.
The number of items in a list stays visible when they are hidden, and so does the set of field names an entry has.

## Hashes

A field's **digest** is the SHA-256 of the canonical JSON of the three-item array `[salt, name, value]`.
The salt stops anyone who sees only a digest from confirming a guess about the value.

An entry's **hash** is the SHA-256 of the canonical JSON of this object:

```text
{"digests": {<name>: <digest>, ...}, "prev": <prev>, "seq": <seq>}
```

`digests` holds the digest of every field, disclosed or hidden.
Canonical JSON sorts its keys, which gives ADR-0002's order by field name.
For a hidden field, the verifier uses the digest the line gives. For a disclosed field, it computes the digest from the salt, name, and value.
Hiding a field therefore leaves the entry's hash unchanged.

## Chains

A record verifies when its entries form one chain:

1. The first entry has `seq` 0 and `prev` `null`.
2. Each later entry's `seq` is one more than the one before it, and its `prev` is the hash of the one before it.
3. Each entry's `hash` equals the hash computed from its fields, `prev`, and `seq`.

Part of a record, such as an evidence slice, may start at any entry. Its first entry has `prev` `null` only when its `seq` is 0, and rules 2 and 3 hold from there.

A chain cannot show that entries were cut from its end.
[ADR-0002](decisions/0002-evidence-record.md) covers that with chain heads recorded outside the repository and in commit trailers.
Until heads are signed, the record is tamper-evident, not tamper-proof: someone with local access can rewrite every entry written after the last head that left the machine.

## Example

This entry has three fields, with the salts `11…11`, `22…22`, and `33…33`:

```text
{"fields":{"client":{"salt":"11111111111111111111111111111111","value":"example-client"},"kind":{"salt":"22222222222222222222222222222222","value":"opened"},"v":{"salt":"33333333333333333333333333333333","value":1}},"hash":"5fb98b68ea04683af05f92047e02e8110753fa20aaa257589942b35e803d4652","prev":null,"seq":0}
```

The field digests are the SHA-256 of these arrays:

| Field    | Digest input                                                     | Digest                                                             |
| :------- | :--------------------------------------------------------------- | :----------------------------------------------------------------- |
| `client` | `["11111111111111111111111111111111","client","example-client"]` | `49c8b3ccbb36a98703c529e7df9798e308bab18db36fa937321cc0e6848b3c64` |
| `kind`   | `["22222222222222222222222222222222","kind","opened"]`           | `024c14ebb4fff81f6bd92f56c98c718419087ef5269aa21fd3c910c2481a3cca` |
| `v`      | `["33333333333333333333333333333333","v",1]`                     | `12f9866cff4266bd03e0073ea167aef417436d751a3f6d5db58a5240af243c7e` |

The entry's hash is the SHA-256 of:

```text
{"digests":{"client":"49c8b3ccbb36a98703c529e7df9798e308bab18db36fa937321cc0e6848b3c64","kind":"024c14ebb4fff81f6bd92f56c98c718419087ef5269aa21fd3c910c2481a3cca","v":"12f9866cff4266bd03e0073ea167aef417436d751a3f6d5db58a5240af243c7e"},"prev":null,"seq":0}
```

which is `5fb98b68ea04683af05f92047e02e8110753fa20aaa257589942b35e803d4652`.

With `client` hidden, the same entry reads as follows, and has the same hash:

```text
{"fields":{"client":{"digest":"49c8b3ccbb36a98703c529e7df9798e308bab18db36fa937321cc0e6848b3c64"},"kind":{"salt":"22222222222222222222222222222222","value":"opened"},"v":{"salt":"33333333333333333333333333333333","value":1}},"hash":"5fb98b68ea04683af05f92047e02e8110753fa20aaa257589942b35e803d4652","prev":null,"seq":0}
```

Malefica's tests read this example from this page and check it, so the page and the code cannot drift apart.
