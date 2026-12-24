# Bible translations

A _Textus_, a _Lekció_ or a Bible step in the Order of Service is looked up in the translation you
pick for it.

| Code                                    | Translation                                                            | Source                      | API key                            |
| --------------------------------------- | ---------------------------------------------------------------------- | --------------------------- | ---------------------------------- |
| `UF_v2`                                 | Újfordítású Biblia (1990)                                              | api.nyiregyhazimetodista.hu | no                                 |
| `RUF_v2`                                | Revideált új fordítás (2014), the default in the Apple app and Sanctum | api.nyiregyhazimetodista.hu | no                                 |
| `RK2011_v2`                             | Revideált Károli (2011)                                                | api.nyiregyhazimetodista.hu | no                                 |
| `KAROLI1908_v2`                         | Károli Gáspár (1908)                                                   | api.nyiregyhazimetodista.hu | no                                 |
| `EFO_v2`                                | Egyszerű fordítás (2012)                                               | api.nyiregyhazimetodista.hu | no                                 |
| `RUF`, `KG`, `KNB`, `SZIT`, `BD`, `STL` | The classic translations                                               | szentiras.eu                | yes, in the Szentírás.eu connector |

## Use it

**Mac, iPhone and iPad:** in the event editor, or when adding a Bible step, choose the translation
next to the reference.

**Classic UI:** choose it from the list beside _Textus_ or _Lekció_ in the event form.

**Sanctum** always looks references up in `RUF_v2`.

## Verse numbers

`RK2011_v2`, `KAROLI1908_v2` and `EFO_v2` use the numbering of the v2 Bible API, which in some
places is the English one. The outpouring of the Spirit is `Jóel 3,1` in `RUF_v2` but `Jóel 2,28`
in these three, and some psalms are one or two verses off because the heading isn't counted. Check
the verses shown under the reference before you save.

## API

- REST: `GET /api/bible/verses?reference=Jn 3,16&translation=RK2011_v2`
- MCP: the `bible_verses` tool, with the same `reference` and `translation`
- WebSocket: no command looks up a passage; events and Order of Service steps carry the
  translation code with their reference.

An unknown `_v2` code is refused with 502.
