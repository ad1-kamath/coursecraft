# languages-arabic (sample course)

A small safety course in Arabic (`language: ar`) with right-to-left paragraphs, a bulleted list, a button and a multiple-choice question with feedback, in the same format as `examples/hello-course`.

```sh
cargo run -p coursecraft-cli -- validate examples/languages-arabic/course.json
cargo run -p coursecraft-cli -- simulate examples/languages-arabic/course.json examples/languages-arabic/pass.inputs.json
```
