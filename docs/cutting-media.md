# Cut video and audio on the timeline

You can remove any part of a video or sound clip, and trim its start and end, right on the slide timeline. Nothing else on the timeline moves: shortening a clip never shifts other objects, and the clip's own bar follows its new length only when its end was the clip's end.

## Remove a part

1. Select the clip on the timeline and put the playhead where the removed part should start.
2. **Split at playhead** marks the spot (a thin line appears on the clip's bar). Split again at the end of the part to remove.
3. Select the part to remove: click it, or drag a range on the bar with Alt held.
4. Choose **Remove**. The part disappears from the bar and from playback, shown as a join; hovering a join tells you how much was removed.

You can also drag either edge of a removed part to a new place.

## Put a part back

Click a join to select the removed part, then choose **Restore** — or drag its edge back. Properties › Object lists every removed part with its exact start and end times, with Restore per part and Restore all. Restoring never moves other objects.

## Trim the ends

A selected clip's bar carries **Trim start** and **Trim end** grips just inside its ends. Drag a grip (its times show while you drag; the change applies on release) or set the times in Properties. Trimming never leaves an empty clip.

## The original stays in the course

Cuts are settings on the clip, stored next to the trim in the course file. The whole original file stays in the course, so a cut can be changed, moved or undone at any time, and the editor preview simply skips over removed parts. A cue point inside a removed part does not fire while that part is removed (validation warns and names it); it comes back with the part, at the moment the kept clip reaches it.

One exception: a **Resource download** of the same file still contains the whole original, removed parts and all, because the download is the file itself. Publishing is different — see below.

## Publishing renders these clips

At publish time, every clip with removed parts is encoded into a new media file that holds only the kept parts, with the sound carried across the joins. Learners get one seamless file: the removed parts are not in the package at all, and cue points, captions and the clip's length already match the kept clip. If that encode fails, publishing stops and names the clip instead of quietly shipping the original.

Rendering takes time the first time a set of cuts is published — roughly 17 to 19 seconds per minute of 1080p video on a recent Mac, less for sound or smaller video. Results are cached, so republishing an unchanged clip costs nothing, and only changed cuts re-encode. A clip with trim only publishes exactly as before, with no rendering.

Two clips that use one file with different removed parts each get their own rendered file. The original file is packaged only when something else still needs it — a clip without cuts, or a Resource download of the same file.
