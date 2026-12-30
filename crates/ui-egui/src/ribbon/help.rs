//! One-sentence help text for ribbon controls whose [`super::spec::Item`]
//! does not carry an inline `help` string.
//!
//! Every string here is English source text routed through `tl!` when
//! [`super::tooltip`] builds a control's hover text.

use super::spec;

const HELP_ENTRIES: &[(&str, &str)] = &[
    // Insert: the menus with the less used controls
    (
        "insert.more_text",
        "Insert a caption, a slide number, a variable reference, a symbol or a hyperlink.",
    ),
    (
        "insert.more_media",
        "Insert a web page, a website video or an animation.",
    ),
    (
        "insert.more_interactive",
        "Insert a slider, dial, marker, spotlight or scrolling panel, or open the variables.",
    ),
    (
        "insert.more_slide",
        "Convert the slide to a custom question or change its mouse pointer.",
    ),
    // Clipboard & Paste / Copy menus
    (
        "paste.destination",
        "Paste clipboard items using the destination theme formatting.",
    ),
    (
        "paste.keep_source",
        "Paste clipboard items while keeping their original formatting.",
    ),
    (
        "paste.text_only",
        "Paste only the plain text from the clipboard without formatting.",
    ),
    (
        "paste.special",
        "Choose a specific clipboard format before pasting.",
    ),
    (
        "copy.copy",
        "Copy the selected objects or text to the clipboard.",
    ),
    (
        "copy.duplicate",
        "Create a duplicate of the selected objects or slides.",
    ),
    (
        "clipboard.paste",
        "Paste the contents of the clipboard onto the current slide.",
    ),
    (
        "clipboard.cut",
        "Cut the selected objects or text to the clipboard.",
    ),
    (
        "clipboard.copy",
        "Copy the selected objects or text to the clipboard.",
    ),
    (
        "clipboard.select_all",
        "Select all objects on the current slide or layer.",
    ),
    // Home › Slide
    (
        "slide.apply_layout",
        "Apply a master layout to the selected slides.",
    ),
    (
        "slide.focus_order",
        "Set the keyboard tab and screen-reader reading order for this slide.",
    ),
    (
        "slide.duplicate",
        "Duplicate the selected slides in the current scene.",
    ),
    // Home › Font
    (
        "font.text_styles",
        "Apply or manage named text styles for consistent typography.",
    ),
    ("font.family", "Choose a font family for the selected text."),
    ("font.size", "Set the size of the selected text in points."),
    (
        "font.grow",
        "Increase the font size of the selected text by one step.",
    ),
    (
        "font.shrink",
        "Decrease the font size of the selected text by one step.",
    ),
    (
        "font.clear",
        "Remove character formatting from the selected text while keeping links.",
    ),
    ("font.bold", "Toggle bold formatting on the selected text."),
    (
        "font.italic",
        "Toggle italic formatting on the selected text.",
    ),
    (
        "font.underline",
        "Toggle an underline on the selected text.",
    ),
    (
        "font.strikethrough",
        "Toggle a line through the middle of the selected text.",
    ),
    ("font.shadow", "Toggle a drop shadow on the selected text."),
    (
        "font.spacing",
        "Adjust the horizontal spacing between characters.",
    ),
    (
        "font.case",
        "Change the capitalisation of the selected text.",
    ),
    (
        "font.highlight",
        "Set the background highlight colour behind the selected text.",
    ),
    (
        "font.fill",
        "Fill the whole text box behind its text with a colour, or remove the fill.",
    ),
    ("font.color", "Change the colour of the selected text."),
    // Home › Paragraph
    (
        "paragraph.bullets",
        "Toggle a bulleted list on the selected paragraphs.",
    ),
    (
        "paragraph.numbering",
        "Toggle a numbered list on the selected paragraphs.",
    ),
    (
        "paragraph.indent_less",
        "Decrease the indentation level of the selected paragraphs.",
    ),
    (
        "paragraph.indent_more",
        "Increase the indentation level of the selected paragraphs.",
    ),
    (
        "paragraph.line_spacing",
        "Adjust the vertical spacing between lines in a paragraph.",
    ),
    (
        "paragraph.align_left",
        "Align the selected paragraphs to the left edge.",
    ),
    (
        "paragraph.align_center",
        "Centre the selected paragraphs horizontally.",
    ),
    (
        "paragraph.align_right",
        "Align the selected paragraphs to the right edge.",
    ),
    (
        "paragraph.justify",
        "Align the selected paragraphs to both left and right edges.",
    ),
    (
        "paragraph.direction",
        "Change the reading and flow direction of the text.",
    ),
    (
        "paragraph.reading_direction",
        "Set the reading direction of the selected paragraphs: automatic, left to right, or right to left.",
    ),
    (
        "paragraph.align_text",
        "Align text vertically within its text box or shape.",
    ),
    // Home › Drawing
    (
        "drawing.arrange",
        "Change stacking order, alignment, grouping, or rotation of objects.",
    ),
    (
        "drawing.quick_styles",
        "Apply a preset fill, border, and shadow style to the selected shape.",
    ),
    (
        "drawing.fill",
        "Set the interior fill colour of the selected shape.",
    ),
    (
        "drawing.outline",
        "Set the border colour and style of the selected shape.",
    ),
    (
        "drawing.effect",
        "Apply shadow or glow effects to the selected shape.",
    ),
    // Home (Course Map variant)
    ("map.paste", "Paste copied slides into the selected scene."),
    ("map.cut", "Cut the selected slides to the clipboard."),
    ("map.copy", "Copy the selected slides to the clipboard."),
    (
        "map.start_section",
        "Mark the selected slide as the starting slide of its scene.",
    ),
    (
        "map.question_banks",
        "Open and manage question banks for randomised quizzes.",
    ),
    (
        "map.apply_layout",
        "Apply a master layout to the selected slides.",
    ),
    (
        "map.duplicate",
        "Duplicate the selected slides in the course map.",
    ),
    // Insert tab
    (
        "picture.file",
        "Insert an image file from your computer onto the slide.",
    ),
    (
        "picture.library",
        "Insert an image from the course media library.",
    ),
    (
        "picture.screenshot",
        "Choose a screen, a window or an area, and insert a still picture of it onto the slide.",
    ),
    (
        "slide_number.of_total",
        "Insert dynamic tokens showing the current slide and total count.",
    ),
    (
        "video.file",
        "Insert a video file from your computer onto the slide.",
    ),
    (
        "video.website",
        "Embed an online video using a web address.",
    ),
    (
        "video.library",
        "Insert a video from the course media library.",
    ),
    (
        "audio.file",
        "Insert an audio file from your computer onto the slide.",
    ),
    (
        "audio.library",
        "Insert an audio clip from the course media library.",
    ),
    (
        "audio.record",
        "Record narration directly from your microphone.",
    ),
    (
        "audio.tts",
        "Generate spoken narration audio from written text.",
    ),
    (
        "audio.ai",
        "Generate spoken narration, sound effects, or music with AI.",
    ),
    (
        "audio.options",
        "Set the background audio that plays across the course.",
    ),
    (
        "input.text",
        "Insert a text entry field where learners can type an answer.",
    ),
    (
        "input.checkbox",
        "Insert a checkbox control for learner selections.",
    ),
    (
        "input.radio",
        "Insert radio buttons for single-choice learner selections.",
    ),
    (
        "insert.camera_zoom",
        "Insert a camera zoom to pan and zoom across part of the slide.",
    ),
    (
        "insert.video",
        "Insert a video from a file, website, or the media library.",
    ),
    (
        "insert.audio",
        "Insert audio from a file, microphone, or text-to-speech.",
    ),
    (
        "insert.table",
        "Insert a table with rows and columns onto the slide.",
    ),
    (
        "insert.hyperlink",
        "Add a clickable link to open a web address or jump to a slide.",
    ),
    (
        "insert.slider",
        "Insert an interactive slider bound to a numeric variable.",
    ),
    (
        "insert.dial",
        "Insert a rotary dial bound to a numeric variable.",
    ),
    (
        "insert.hotspot",
        "Insert an invisible clickable hotspot area on the slide.",
    ),
    (
        "insert.input",
        "Insert a learner input control such as text entry, checkbox, or radio.",
    ),
    (
        "insert.marker",
        "Insert an interactive callout marker with a pop-up label.",
    ),
    (
        "insert.scroll_panel",
        "Insert a scrollable container for tall content.",
    ),
    // Slides tab
    (
        "import.pptx",
        "Import slides from a PowerPoint presentation.",
    ),
    (
        "import.scorm",
        "Import an existing SCORM package as a new project.",
    ),
    (
        "import.questions",
        "Import quiz questions from a CSV spreadsheet.",
    ),
    (
        "import.document",
        "Generate a course outline from a document.",
    ),
    (
        "import.outline",
        "Create scenes and slides from a structured outline.",
    ),
    (
        "slides.import",
        "Import slides, questions, or packages from another source.",
    ),
    ("slides.duplicate", "Duplicate the selected slides."),
    (
        "slides.banks",
        "Open and manage question banks for randomised draws.",
    ),
    (
        "slides.results",
        "Insert a results slide to score and report quiz performance.",
    ),
    (
        "slides.certificate",
        "Insert a completion certificate slide for learners.",
    ),
    (
        "slides.slide_master",
        "Switch to Slide Master view to edit shared layouts.",
    ),
    (
        "slides.feedback_layouts",
        "Switch to Feedback Layouts view to edit quiz feedback layers.",
    ),
    // View tab
    ("view.slide", "Switch to Normal slide editing view."),
    (
        "view.slide_master",
        "Switch to Slide Master view to edit shared slide layouts.",
    ),
    (
        "view.feedback_layouts",
        "Switch to Feedback Layouts view to edit question feedback layers.",
    ),
    (
        "view.fit",
        "Zoom the slide canvas to fit inside the editor window.",
    ),
    ("view.zoom_in", "Zoom in on the slide canvas."),
    ("view.zoom_out", "Zoom out on the slide canvas."),
    ("view.zoom_100", "Reset the slide canvas zoom to 100%."),
    (
        "view.rulers",
        "Show or hide rulers along the slide canvas edges.",
    ),
    (
        "view.grid",
        "Show or hide the alignment grid on the slide canvas.",
    ),
    ("view.guides", "Show or hide draggable alignment guides."),
    (
        "view.snap_grid",
        "Snap moved and resized objects to the grid.",
    ),
    (
        "view.snap_guides",
        "Snap moved and resized objects to guides and other objects.",
    ),
    (
        "view.flow_arrows",
        "Show or hide jump and link flow arrows in the Scenes panel.",
    ),
    (
        "view.show_off_slide_objects",
        "Show or hide objects in the work area around the slide.",
    ),
    ("view.panel_slides", "Show or hide the Scenes panel."),
    ("view.panel_timeline", "Show or hide the Timeline panel."),
    (
        "view.panel_properties",
        "Show or hide the Properties panel: object, animation, slide and course settings.",
    ),
    ("view.light", "Use the light editor appearance."),
    ("view.dark", "Use the dark editor appearance."),
    (
        "view.system",
        "Match the editor appearance to your operating system theme.",
    ),
    // Design tab
    (
        "design.colors",
        "Choose or customise the colour palette for this theme.",
    ),
    (
        "design.fonts",
        "Choose or create heading and body font pairs for this theme.",
    ),
    (
        "design.background_styles",
        "Apply a preset background fill style to the selected slides.",
    ),
    (
        "design.hide_background",
        "Hide objects inherited from the slide master on this slide.",
    ),
    // Transitions tab
    (
        "transitions.options",
        "Choose the direction or variant for the slide transition.",
    ),
    (
        "transitions.duration",
        "Set how long the slide transition takes in seconds.",
    ),
    // Animations tab
    (
        "animations.painter",
        "Copy animations from the selected object to another object.",
    ),
    (
        "animations.entrance_options",
        "Choose the direction or variant for the entrance animation.",
    ),
    (
        "animations.entrance_duration",
        "Set the duration of the entrance animation in seconds.",
    ),
    (
        "animations.exit_options",
        "Choose the direction or variant for the exit animation.",
    ),
    (
        "animations.exit_duration",
        "Set the duration of the exit animation in seconds.",
    ),
    (
        "animations.size_position",
        "Open Size and Position in the Properties panel.",
    ),
    // AI tab
    (
        "ai.insert_text",
        "Generate new slide text with AI and insert it.",
    ),
    (
        "ai.edit_text",
        "Rewrite, shorten, or adjust the selected text with AI.",
    ),
    (
        "ai.summary",
        "Generate a summary slide from the course content.",
    ),
    ("ai.insert_image", "Generate and insert an image with AI."),
    (
        "ai.insert_audio",
        "Generate spoken narration, sound effects, or music with AI.",
    ),
    (
        "ai.audio.narration",
        "Generate spoken narration audio from text.",
    ),
    (
        "ai.audio.narration_again",
        "Find the narration whose slide notes changed and make it again with the same voice.",
    ),
    ("ai.audio.effect", "Generate a sound effect with AI."),
    ("ai.audio.music", "Generate background music with AI."),
    (
        "ai.transcribe",
        "Write down what an audio or video clip says, with the time of each word. Works offline.",
    ),
    (
        "ai.captions_from_transcript",
        "Make the clip's captions from its transcript, ready to correct and save.",
    ),
    (
        "ai.sync_narration",
        "Make text and bullets appear when the narration says them.",
    ),
    (
        "ai.speech_models",
        "Download, choose or remove the speech models used on this computer.",
    ),
    (
        "ai.quiz",
        "Generate a multi-question quiz from the course content.",
    ),
    (
        "ai.question",
        "Generate a single quiz question from the current slide.",
    ),
    (
        "ai.panel",
        "Open the AI chat panel to work with a connected agent.",
    ),
    (
        "ai.connect_agent",
        "Configure an AI provider or local agent connection.",
    ),
    ("ai.settings", "Open AI provider and model settings."),
    (
        "ai.automation",
        "Allow external tools and agents to drive CourseCraft via MCP.",
    ),
    // Help tab
    ("help.guide", "Open the CourseCraft user guide."),
    ("help.shortcuts", "View the list of keyboard shortcuts."),
    (
        "help.tutorials",
        "Walk through guided lessons in a practice course.",
    ),
    ("help.welcome", "Open the start screen and recent projects."),
    ("help.github", "Open the CourseCraft repository on GitHub."),
    ("help.report", "Report a bug or problem with CourseCraft."),
    ("help.suggest", "Suggest a new feature or improvement."),
    (
        "help.check_updates",
        "Check whether a newer version of CourseCraft is available.",
    ),
    (
        "help.system_info",
        "Copy system and graphics driver details for bug reports.",
    ),
    (
        "help.about",
        "View version and licence details for CourseCraft.",
    ),
    // Shared contextual Arrange
    (
        "ctx.group",
        "Group the selected objects into a single movable unit.",
    ),
    (
        "ctx.ungroup",
        "Break the selected group back into individual objects.",
    ),
    (
        "ctx.regroup",
        "Put ungrouped objects back into their former group.",
    ),
    ("ctx.rotate", "Rotate or flip the selected objects."),
    (
        "ctx.x",
        "Set the horizontal position of the selected object in pixels.",
    ),
    (
        "ctx.y",
        "Set the vertical position of the selected object in pixels.",
    ),
    (
        "ctx.width",
        "Set the width of the selected object in pixels.",
    ),
    (
        "ctx.height",
        "Set the height of the selected object in pixels.",
    ),
    // Drawing Tools › Format
    ("drawing_fmt.text_box", "Insert a text box onto the slide."),
    (
        "drawing_fmt.styles",
        "Apply a preset fill, outline, and shadow style to the shape.",
    ),
    (
        "drawing_fmt.fill",
        "Set the interior fill colour of the selected shape.",
    ),
    (
        "drawing_fmt.outline",
        "Set the border colour and thickness of the selected shape.",
    ),
    (
        "drawing_fmt.effect",
        "Apply shadow or glow effects to the selected shape.",
    ),
    // Button Tools › Format
    (
        "button_fmt.icons",
        "Choose an icon to display inside the selected button.",
    ),
    (
        "button_fmt.icon_align",
        "Place the button icon to the left or right of its label.",
    ),
    (
        "button_fmt.icon_color",
        "Change the colour of the button icon.",
    ),
    (
        "button_fmt.icon_remove",
        "Remove the icon from the selected button.",
    ),
    (
        "button_fmt.styles",
        "Apply a preset visual style to the selected button.",
    ),
    (
        "button_fmt.fill",
        "Set the background fill colour of the selected button.",
    ),
    (
        "button_fmt.border",
        "Set the border colour and width of the selected button.",
    ),
    (
        "button_fmt.effects",
        "Apply shadow or bevel effects to the selected button.",
    ),
    // Icon Tools › Format
    (
        "icon_fmt.filled",
        "Use the filled style for the selected icon.",
    ),
    (
        "icon_fmt.outlined",
        "Use the outlined style for the selected icon.",
    ),
    (
        "icon_fmt.round",
        "Use rounded strokes for the selected icon.",
    ),
    ("icon_fmt.sharp", "Use sharp corners for the selected icon."),
    (
        "icon_fmt.no_background",
        "Remove the background badge behind the selected icon.",
    ),
    (
        "icon_fmt.circle",
        "Place the selected icon inside a circular badge.",
    ),
    (
        "icon_fmt.square",
        "Place the selected icon inside a square badge.",
    ),
    (
        "icon_fmt.rounded",
        "Place the selected icon inside a rounded square badge.",
    ),
    (
        "icon_fmt.x",
        "Set the horizontal position of the selected icon in pixels.",
    ),
    (
        "icon_fmt.y",
        "Set the vertical position of the selected icon in pixels.",
    ),
    (
        "icon_fmt.width",
        "Set the width of the selected icon in pixels.",
    ),
    (
        "icon_fmt.height",
        "Set the height of the selected icon in pixels.",
    ),
    // Spotlight Tools › Format
    (
        "spotlight_fmt.unlink",
        "Unlink this spotlight from its target objects so it stands alone.",
    ),
    (
        "spotlight_fmt.targets",
        "View or manage the objects highlighted by this spotlight.",
    ),
    (
        "spotlight_fmt.veil",
        "Change the colour of the dimmed veil around the spotlight.",
    ),
    (
        "spotlight_fmt.opacity",
        "Set the opacity of the dimmed veil around the spotlight.",
    ),
    (
        "spotlight_fmt.padding",
        "Set the extra space around each spotlight cutout in pixels.",
    ),
    (
        "spotlight_fmt.hole_match",
        "Match each spotlight cutout to its target object shape.",
    ),
    (
        "spotlight_fmt.hole_rectangle",
        "Use a rectangular cutout around each target object.",
    ),
    (
        "spotlight_fmt.hole_rounded",
        "Use a rounded rectangular cutout around each target object.",
    ),
    (
        "spotlight_fmt.hole_ellipse",
        "Use an elliptical cutout around each target object.",
    ),
    (
        "spotlight_fmt.shape",
        "Change the cutout shape of a standalone spotlight.",
    ),
    (
        "spotlight_fmt.reveal",
        "Choose the entrance effect for the spotlight.",
    ),
    (
        "spotlight_fmt.reveal_duration",
        "Set how long the spotlight entrance takes in seconds.",
    ),
    (
        "spotlight_fmt.reveal_easing",
        "Choose the easing curve for the spotlight entrance.",
    ),
    (
        "spotlight_fmt.reveal_preview",
        "Preview the spotlight entrance animation on the canvas.",
    ),
    (
        "spotlight_fmt.hide",
        "Choose the exit effect for the spotlight.",
    ),
    (
        "spotlight_fmt.hide_duration",
        "Set how long the spotlight exit takes in seconds.",
    ),
    (
        "spotlight_fmt.hide_easing",
        "Choose the easing curve for the spotlight exit.",
    ),
    (
        "spotlight_fmt.hide_preview",
        "Preview the spotlight exit animation on the canvas.",
    ),
    // Picture Tools › Format
    (
        "picture_fmt.zoom",
        "Allow learners to click this picture to zoom it larger.",
    ),
    (
        "picture_fmt.x",
        "Set the horizontal position of the selected picture in pixels.",
    ),
    (
        "picture_fmt.y",
        "Set the vertical position of the selected picture in pixels.",
    ),
    (
        "picture_fmt.width",
        "Set the width of the selected picture in pixels.",
    ),
    (
        "picture_fmt.height",
        "Set the height of the selected picture in pixels.",
    ),
    // Video Tools › Options
    (
        "video_opt.play",
        "Preview the selected video on the canvas.",
    ),
    (
        "video_opt.volume",
        "Set the playback volume for the selected video.",
    ),
    (
        "video_opt.play_mode",
        "Choose whether the video plays automatically or when clicked.",
    ),
    (
        "video_opt.controls",
        "Show or hide the learner playback controls on the video.",
    ),
    // Audio Tools › Options
    (
        "audio_opt.play",
        "Preview the selected audio clip in the editor.",
    ),
    (
        "audio_opt.volume",
        "Set the playback volume for the selected audio clip.",
    ),
    // Table Tools › Layout
    (
        "table_layout.delete_row",
        "Delete the selected row from the table.",
    ),
    (
        "table_layout.delete_column",
        "Delete the selected column from the table.",
    ),
    (
        "table_layout.insert_above",
        "Insert a new row above the selected cell.",
    ),
    (
        "table_layout.insert_below",
        "Insert a new row below the selected cell.",
    ),
    (
        "table_layout.insert_left",
        "Insert a new column to the left of the selected cell.",
    ),
    (
        "table_layout.insert_right",
        "Insert a new column to the right of the selected cell.",
    ),
    (
        "table_layout.merge",
        "Merge the selected table cells into one cell.",
    ),
    (
        "table_layout.row_height",
        "Set the height of the selected table row.",
    ),
    (
        "table_layout.column_width",
        "Set the width of the selected table column.",
    ),
    (
        "table_layout.align_top",
        "Align cell text to the top of the cell.",
    ),
    (
        "table_layout.align_middle",
        "Centre cell text vertically within the cell.",
    ),
    (
        "table_layout.align_bottom",
        "Align cell text to the bottom of the cell.",
    ),
    // Question Tools › Design
    (
        "question_design.feedback_layouts",
        "Switch to Feedback Layouts view to edit feedback layer layouts.",
    ),
    (
        "question_design.feedback",
        "Choose whether the question shows feedback by question, choice, or none.",
    ),
    (
        "question_design.results",
        "Choose which results slide scores this question.",
    ),
    (
        "question_design.score",
        "Choose whether points are awarded by question or by choice.",
    ),
    (
        "question_design.attempts",
        "Set how many tries learners get on this question.",
    ),
    // Slide Master & Feedback Layouts
    (
        "master.placeholder.text",
        "Insert a text placeholder onto the master layout.",
    ),
    (
        "master.placeholder.picture",
        "Insert a picture placeholder onto the master layout.",
    ),
    (
        "master.placeholder.media",
        "Insert a video or audio placeholder onto the master layout.",
    ),
    (
        "master.placeholder.content",
        "Insert a general content placeholder onto the master layout.",
    ),
    ("master.delete", "Delete the selected master or layout."),
    ("master.rename", "Rename the selected master or layout."),
    (
        "master.preserve",
        "Keep this master from being removed when unused.",
    ),
    (
        "master.duplicate_layout",
        "Create a duplicate of the selected master layout.",
    ),
    (
        "master.placeholder",
        "Insert a content placeholder onto the selected layout.",
    ),
    (
        "master.title",
        "Show or hide the title placeholder on this layout.",
    ),
    ("master.themes", "Apply a visual theme to the slide master."),
    (
        "master.colors",
        "Choose or customise the theme colour palette.",
    ),
    ("master.fonts", "Choose or customise the theme font pair."),
    (
        "master.background_styles",
        "Apply a background fill style to the master or layout.",
    ),
    (
        "master.hide_background",
        "Hide master background graphics on this layout.",
    ),
];

/// Look up the one-sentence help text for a ribbon item by its `id`.
#[must_use]
pub fn for_item(id: &str) -> Option<&'static str> {
    HELP_ENTRIES
        .iter()
        .find_map(|&(entry_id, help)| (entry_id == id).then_some(help))
}

/// Effective help sentence for `item`: its inline `item.help` if non-empty,
/// otherwise [`for_item`].
#[must_use]
pub fn effective_help(item: &spec::Item) -> &'static str {
    if !item.help.is_empty() {
        item.help
    } else {
        for_item(item.id).unwrap_or("")
    }
}

/// Every `(id, help)` entry in the lookup table, for completeness tests.
#[must_use]
pub fn all_entries() -> &'static [(&'static str, &'static str)] {
    HELP_ENTRIES
}
