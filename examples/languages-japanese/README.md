# languages-japanese (sample course)

A small safety course in Japanese (`language: ja`) with a long paragraph that wraps with kinsoku punctuation rules and a text-entry (fill-in) question, in the same format as `examples/hello-course`.

```sh
cargo run -p coursecraft-cli -- validate examples/languages-japanese/course.json
cargo run -p coursecraft-cli -- simulate examples/languages-japanese/course.json examples/languages-japanese/pass.inputs.json
```
