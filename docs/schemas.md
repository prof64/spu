# SPU schemas

The [format](spec.md) says what a sprite file can hold. It does not say what
the sprites of one game or one library do hold: which views, which
animations, how each loops, which cues and looks. A **schema** says that, so
that a game can play any sprite written to it, and a tool can list what a
sprite still lacks.

- A schema is a small JSON document, published at an address.
- **The address is the schema's name.** A sprite names the schema it follows
  by that address ([`schm`](spec.md#chunks)). A changed schema is a new
  schema, at a new address; put a number in it.
- **Drawing a sprite never needs its schema.** The reference picture of a
  view, an animation, a tick and some looks comes from the file alone. A
  schema is for deciding what to play and when: a game is written for one
  schema and has its rules built in. Only a general tool, a checker or an
  editor, reads a schema it was not written for, and it may fetch it from
  its address or be given a copy.

## The document

```json
{
  "spu-schema": 1,
  "url": "https://example.net/schemas/critter/1.json",
  "name": "Critter",
  "about": "A creature in a battle, seen from the front and from behind.",
  "base": "idle",
  "rest": 0.1,
  "other-views": false,
  "views": [
    { "id": "front", "name": "Front", "lit": true },
    { "id": "back", "name": "Back", "lit": true },
    { "id": "left", "name": "Left", "mirror": "right" },
    { "id": "right", "name": "Right" },
    { "id": "portrait", "name": "Portrait", "canvas": [40, 40] }
  ],
  "animations": [
    { "id": "idle", "name": "Idle", "in": ["*"], "loop": "whole" },
    { "id": "attack", "name": "Attack", "in": ["front", "back"], "loop": "once", "cues": ["strike"], "together": ["front", "back"] },
    { "id": "sleep", "name": "Sleep", "in": ["front", "back"], "loop": "middle" },
    { "id": "frozen", "name": "Frozen", "loop": "middle", "fallback": "idle" }
  ],
  "dials": [
    { "id": "color", "name": "Color", "choices": [{ "look": "shiny", "name": "Shiny", "must": true }] },
    { "id": "emotion", "name": "Emotion", "choices": [{ "look": "happy", "name": "Happy" }, { "look": "sad", "name": "Sad" }] }
  ]
}
```

Every `name` and `about` is for people. A key not listed here is an error,
so a misspelled rule is never silently skipped.

| Key | Means |
| --- | --- |
| `spu-schema` | The form this document is written in: 1. |
| `url` | The schema's address, which a sprite following it names exactly. |
| `base` | The id of the sprite's first animation, its [base](spec.md#playing-animations). |
| `rest` | Every animation starts in the pose of the base's first tick, and every one that ends, ends in it, so that a switch has little to settle. The number is how far apart the two outlines may be: see below. Left out, there is no such rule. |
| `other-views` | Whether a sprite may have views the schema does not list. `true` when left out. |
| `views` | The views a sprite has. |
| `animations` | The animations a schema knows. A sprite may have others. |
| `dials` | The looks a schema knows, grouped by what they change. A sprite may have others. |

### Views

A view is a must unless it says `"must": false` or names a `mirror`.

| Key | Means |
| --- | --- |
| `id` | The view's id in the sprite. |
| `must` | `false`: a sprite may leave the view out. |
| `mirror` | A sprite may leave the view out, and a game then shows the named view mirrored left to right. A creature that looks different from its two sides draws both. |
| `lit` | `true`: the view has a Light sheet. |
| `canvas` | The exact width and height of the view's canvas. |

### Animations

| Key | Means |
| --- | --- |
| `id` | The animation's id in the sprite. |
| `in` | The views it is a must in: view ids, or the start of one followed by `*` (`map-*`; `*` alone is every view). A view left out of the sprite asks nothing. In any other view a sprite may have the animation or not. |
| `loop` | How every motion of it loops, or a list of the ways it may: `once` (no loop), `whole` (from tick 0 to its length), `hold` (a way in, then a loop that runs to its length, so it never ends by itself), `middle` (a way in, a loop and a way out). Left out, any. |
| `cues` | Names of cues every motion of it has. |
| `together` | Views in which its motions have the same length, loop and cues, so that a game showing both keeps them in step. |
| `fallback` | The animation a game plays in a view where the sprite does not have this one. Left out, a game plays nothing for it and the base goes on. |
| `rest` | `false`: the schema's `rest` does not apply to it (a walk starts mid-stride). |

What `in`, `loop`, `cues`, `together` and `rest` ask holds in every view
where the sprite has the animation, a must or not.

**Rest.** Two pictures are compared with no looks active: the base's tick 0,
and the animation's tick 0 (and, for one that ends, its last tick). Count
the pixels that one picture draws and the other does not; divide by the
pixels the base's picture draws. That share must not be more than `rest`.
Colors do not count, so shut eyes and a flame that flickers are no
difference; `0` asks for the same outline exactly. A motion ends unless it
has a loop that runs to its length.

### Dials

A dial is one thing about the sprite that a person or a game chooses: its
color, its eyes, its emotion. Its choices are looks of the sprite. A game
has at most one choice of a dial active at a time; with none active, the
sprite's plain look shows. Looks from different dials combine.

| Key | Means |
| --- | --- |
| `look` | The look's id in the sprite. |
| `must` | `true`: every sprite has the look. Otherwise a sprite may leave it out, and a game asking for it shows the plain look. |

A look changes only the views it has drawings for, so an emotion drawn for
the portrait alone leaves the other views as they were. That needs no rule:
it is how [looks](spec.md#looks-variants) work.

## Checking a sprite

```sh
spu check sprite.spu                      # against the schema it names, fetched from its address
spu check sprite.spu --schema critter.json   # against a copy
spu check *.spu --schema critter.json --json
```

The answer lists what the schema asks for and the sprite does not have
(**missing**), and what the schema lets a sprite leave out and this one does
(**may add**), each as a sentence and as a short code that is the same for
every sprite with that gap (`view:portrait`, `animation:attack`,
`cue:attack:strike`, `loop:sleep`, `start:hit`, `look:shiny`). It also counts
the things asked of the sprite and how many it has. A sprite **follows** its
schema when nothing is missing.

A missing view is one gap: what the view would have to hold is counted, but
not listed.

In Rust: `spu::schema::Schema::read`, then `Schema::check`.
