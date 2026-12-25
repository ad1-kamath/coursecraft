# Slide designs

A short course that shows slide designs and a theme pack: eight slides on eight designs, in the built-in Harbour
pack. One slide has a layer and one is a question.

| Slide | Design | What it shows |
|---|---|---|
| Welcome | Type cover | The title and a subtitle |
| Before you start | Section number | A large section number |
| Start of the day | Text panel | A button that opens a layer, and its Close button |
| Two habits | Two columns | Two text places |
| Spills | Picture edge | A picture that fills its place, with alternative text |
| A good rule | Quote | A quotation and who said it |
| A quick check | Side title | A multiple choice question; the design gives it its background |
| That is all | Closing | A closing line and a Finish button |

Change the look with **Design › Themes**, or a single slide with **Design › Slide designs**. Its words, picture
and triggers stay.

## Build and check

```sh
python3 examples/slide-designs/build.py
cargo run -p coursecraft-cli -- simulate examples/slide-designs/course.json examples/slide-designs/pass.inputs.json
```

`build.py` builds the course with `coursecraft-cli` (`run`, then `apply-pack ... builtin:harbour`), so rebuild it
after the built-in packs or designs change. It runs `validate` and `a11y-check`. The picture comes from the
Safety basics example. The fonts in `media/fonts/` are open fonts, each with its licence.
