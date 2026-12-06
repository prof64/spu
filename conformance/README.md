# SPU conformance suite

Small files that pin down the [SPU format](../docs/spec.md). An implementation
conforms when it:

1. **opens every file in `valid/`** and, for each frame listed in
   `manifest.json`, draws a picture identical to the PNG in `expected/`
   (same size, every pixel's RGBA equal);
2. **plays them as listed**: for each entry in a file's `playing` list,
   starting from the base at tick 0 and making the listed requests and cuts,
   it shows the listed animation and tick at every tick of play, reaches the
   listed cues there, and, where a tick names a picture, draws it, settling
   included;
3. **refuses every file in `invalid/`**;
4. **keeps what it does not understand**: after opening and saving
   `valid/unknown-fields.spu`, the chunk it does not know and the extras are
   still there, and the saved file is byte for byte the one it opened;
5. **keeps the schema a sprite names**: after opening and saving
   `valid/names-a-schema.spu`, the address is still there.

`manifest.json` lists each file with a sentence saying what it demonstrates
or why it is invalid. Each frame names a view, an animation, a tick of its
motion and the active looks, in order. Each `playing` entry names a view and
the requests made in it, each with the tick it is made on and whether it is a
cut; a request made while a tick shows counts from the next tick. Then, for
every tick of play from 0, it gives the animation and its tick that show, the
cues reached, and sometimes the expected picture, with no looks active.

```sh
cargo test --test conformance      # this repository's implementation
cargo run --bin spu-make-conformance   # regenerate the suite (output is reproducible)
```

The art is a made-up 5×6 mark; nothing here comes from a game. The expected
pictures and playing orders are made by the reference library, and several
are also checked from first principles in `tests/conformance.rs`.
