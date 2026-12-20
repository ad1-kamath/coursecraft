# languages-hindi (sample course)

A small safety course in Hindi (`language: hi`) with Devanagari conjuncts and a numbered list, in the same format as `examples/hello-course`.

```sh
cargo run -p coursecraft-cli -- validate examples/languages-hindi/course.json
cargo run -p coursecraft-cli -- simulate examples/languages-hindi/course.json examples/languages-hindi/pass.inputs.json
```
