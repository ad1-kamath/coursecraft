# Recipe: find and fix accessibility problems

1. Check. The JSON report lists every finding with its slide and object:

   ```sh
   coursecraft-cli a11y-check course.json --json > findings.json
   ```

2. Fix what can be fixed automatically first. With no `fixes` list, `course.fix_accessibility` runs every safe fix in one undo step (repeated tab order numbers, invalid phone places, named decorative controls, and empty slide titles from the slide's text). Pass `fixes` to apply one-at-a-time fixes (`text-size`, `target-size`, `autoplay-control`, `phone-hidden-video`, `phone-hidden-way-on`). For everything else, run targeted commands:

   ```json
   [
     { "command": "course.fix_accessibility", "params": {} },
     { "command": "object.update", "params": { "slide": "s-intro", "object": "logo", "description": "Company logo" } },
     { "command": "object.update", "params": { "slide": "s-intro", "object": "divider", "decorative": true } }
   ]
   ```

   Low contrast: use `course.fix_contrast` (or `course.recolor`). Small text on a specific object: `course.fix_accessibility` with `text-size`, or `text.style_range`.

3. Apply and check again. Repeat until the report has no errors:

   ```sh
   coursecraft-cli run course.json fixes.json -o fixed.json
   coursecraft-cli a11y-check fixed.json --json
   ```

4. Render the slides you changed and look at them:

   ```sh
   coursecraft-cli render fixed.json --slide s-intro -o s-intro.png
   ```
