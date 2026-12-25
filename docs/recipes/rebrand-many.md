# Recipe: rebrand many courses

One script, many courses, one command.

1. Write the script (see `examples/batch/rebrand.json`): recolour the old brand colour everywhere, then set the font.

   ```json
   [
     { "command": "course.recolor", "params": { "from": "#2F6FEB", "to": "#0B7A75" } },
     { "command": "course.set_theme", "params": { "font": "Inter" } }
   ]
   ```

2. See what would change, writing nothing:

   ```sh
   coursecraft-cli batch examples/batch/rebrand.json --dir courses --out-dir branded --dry-run
   ```

3. Run it. `--out-dir` writes copies; `--in-place` saves over each course safely:

   ```sh
   coursecraft-cli batch examples/batch/rebrand.json --dir courses --out-dir branded
   ```

4. Swap the logo file in every course (same path, new bytes; it must be the same kind of file):

   ```sh
   coursecraft-cli batch examples/batch/set-logo.json --dir courses --in-place --replace-media logo.png=new-logo.png
   ```

5. Read the table. Any `failed: reason` course was not written; fix it and run again. Then render one slide from a few courses to check the result.

## With a theme pack

A theme pack carries colours, fonts and slide designs together ([spec](../spec/theme-pack.md)). Use a built-in one (`coursecraft-cli packs` lists them) or your own `.cctheme` file.

1. Optional: save the look of a course that is already right.

   ```sh
   coursecraft-cli save-pack branded.ccraft -o ours.cctheme --name "Our look"
   ```

2. Write the script (`examples/batch/theme-pack.json`). `pack` is a built-in key or the path of a pack file; a path is read from the folder you run the command in.

   ```json
   [
     { "command": "theme.apply_pack", "params": { "pack": "builtin:harbour" } }
   ]
   ```

3. See what would change, then run it:

   ```sh
   coursecraft-cli batch examples/batch/theme-pack.json --dir courses --out-dir branded --dry-run
   coursecraft-cli batch examples/batch/theme-pack.json --dir courses --out-dir branded
   ```

   Add `"variant": "Fjord"` for a colour variant, or `"colors_only": true` to change colours and fonts and leave the slide layouts alone. For one course, `coursecraft-cli apply-pack course.ccraft ours.cctheme --preview` says what would change.
