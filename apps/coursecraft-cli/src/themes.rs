//! `designs`, `set-design`, `packs`, `apply-pack` and `save-pack`, and the step runner
//! `run` and `batch` share so that a script can apply a theme pack by name or path.

use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use coursecraft_control::{PackWords, expand_params, save_pack, used_files};
use coursecraft_course::{Course, Slide, builtin_design_key, design_fit};
use coursecraft_engine::{Session, builtin_design_list, builtin_design_probe};
use serde_json::{Value as Json, json};

use crate::{Res, load_project_any, refuse_input_as_output, write_course_output};

/// Run one engine command with the course's files at hand, adding the files a theme
/// pack brings to `media`.
pub(crate) fn run_command<B: AsRef<[u8]> + From<Vec<u8>>>(
    session: &mut Session,
    media: &mut Vec<(String, B)>,
    command: &str,
    mut params: Json,
) -> Res<Json> {
    let added = {
        let held: Vec<(&str, &[u8])> = media
            .iter()
            .map(|(name, bytes)| (name.as_str(), bytes.as_ref()))
            .collect();
        expand_params(command, &mut params, &session.course, &held)?
    };
    let result = session
        .execute(command, &params)
        .map_err(|e| e.to_string())?;
    for (name, bytes) in used_files(&session.course, added) {
        if !media.iter().any(|(held, _)| *held == name) {
            media.push((name, bytes.into()));
        }
    }
    Ok(result)
}

fn print(out: &mut impl Write, text: &str) -> Res<()> {
    writeln!(out, "{text}").map_err(|e| e.to_string())
}

fn print_json(out: &mut impl Write, value: &Json) -> Res<()> {
    print(out, &value.to_string())
}

/// Refuse an output that cannot hold a course, or that is an input or lies inside an
/// input project folder, where its media would land among the input's.
fn check_course_output(course: &Path, out: &Path) -> Res<()> {
    if coursecraft_format::is_theme_pack_path(out) {
        return Err(format!(
            "{}: {}",
            out.display(),
            coursecraft_format::FormatError::ThemePackName
        ));
    }
    refuse_input_as_output(course, out)?;
    if course.is_dir() && coursecraft_publish::output_folder_contains_course(course, out) {
        return Err(format!(
            "{}: the output must not be inside the input course's folder; choose another path",
            out.display()
        ));
    }
    Ok(())
}

fn texts<'a>(value: &'a Json, key: &str) -> Vec<&'a str> {
    value[key]
        .as_array()
        .map(|list| list.iter().filter_map(Json::as_str).collect())
        .unwrap_or_default()
}

// ---------------------------------------------------------------- designs

/// Whether `layout` is a built-in design under its own name, which the list of
/// built-in designs already stands for.
fn is_builtin_design(layout: &Slide) -> bool {
    builtin_design_key(&layout.id).is_some_and(|key| {
        builtin_design_list()
            .iter()
            .any(|d| d.key == key && d.title == layout.title)
    })
}

/// `(name to give `set-design`, title, layout id in `probe`)` of every design a slide
/// under `master` can take, as the editor's gallery lists them.
fn designs_under(course: &Course, master: Option<&str>) -> (Course, Vec<(String, String, String)>) {
    let (probe, layouts) = builtin_design_probe(course, master);
    let mut out: Vec<(String, String, String)> = builtin_design_list()
        .iter()
        .filter_map(|d| {
            let (_, layout) = layouts.iter().find(|(key, _)| *key == d.key)?;
            // A layout the author has named keeps that name.
            let title = probe.master(layout).map_or(d.title, |m| m.title.as_str());
            Some((
                format!("builtin:{}", d.key),
                title.to_owned(),
                layout.clone(),
            ))
        })
        .collect();
    for m in &course.masters {
        if course.is_layout(&m.id)
            && !layouts.iter().any(|(_, id)| *id == m.id)
            && !is_builtin_design(m)
        {
            out.push((m.id.clone(), m.title.clone(), m.id.clone()));
        }
    }
    (probe, out)
}

/// The course to try designs on under one slide master, and the designs as
/// (name to show, title, layout id).
type Family = (Course, Vec<(String, String, String)>);

/// What fits each of `slides` (all slides when empty).
fn designs_report(course: &Course, slides: &[String]) -> Res<Json> {
    for id in slides {
        if course.play_slide(id).is_none() {
            return Err(format!("slide {id:?} does not exist"));
        }
    }
    let mut families: HashMap<Option<String>, Family> = HashMap::new();
    let mut listed: BTreeMap<String, String> = builtin_design_list()
        .iter()
        .map(|d| (format!("builtin:{}", d.key), d.title.to_owned()))
        .collect();
    let wanted = course
        .slides()
        .filter(|s| slides.is_empty() || slides.contains(&s.id))
        .chain(
            slides
                .iter()
                .filter(|id| course.slides().all(|s| s.id != **id))
                .filter_map(|id| course.play_slide(id)),
        );
    let mut out = Vec::new();
    for slide in wanted {
        let (probe, designs) = families
            .entry(slide.master.clone())
            .or_insert_with(|| designs_under(course, slide.master.as_deref()));
        let mut fits = Vec::new();
        let mut unfit = Vec::new();
        for (name, title, layout) in designs.iter() {
            // The course's own name for a design wins over the built-in one.
            let standard = builtin_design_list()
                .iter()
                .any(|d| name.strip_prefix("builtin:") == Some(d.key) && d.title == title);
            if standard {
                listed.entry(name.clone()).or_insert_with(|| title.clone());
            } else {
                listed.insert(name.clone(), title.clone());
            }
            let Some(fit) = design_fit(probe, slide, layout) else {
                continue;
            };
            if fit.fits() {
                fits.push(name.clone());
            } else {
                let reason = fit.reason.unwrap_or_else(|| "content has no place".into());
                unfit.push(json!({ "design": name, "reason": reason }));
            }
        }
        let layout = slide
            .master
            .as_deref()
            .and_then(|id| course.master(id))
            .map(|m| m.title.clone());
        out.push(json!({
            "slide": slide.id,
            "title": slide.title,
            "design": slide.master,
            "design_title": layout,
            "fits": fits,
            "does_not_fit": unfit,
        }));
    }
    let designs: Vec<Json> = listed
        .into_iter()
        .map(|(design, title)| json!({ "design": design, "title": title }))
        .collect();
    Ok(json!({ "designs": designs, "slides": out }))
}

pub(crate) fn run_designs(
    course: &Path,
    slides: &[String],
    as_json: bool,
    out: &mut impl Write,
) -> Res<ExitCode> {
    let loaded = load_project_any(course)?;
    let report = designs_report(&loaded.course, slides)?;
    if as_json {
        print_json(out, &report)?;
        return Ok(ExitCode::SUCCESS);
    }
    print(out, "Designs:")?;
    for design in report["designs"].as_array().into_iter().flatten() {
        print(
            out,
            &format!(
                "  {}  {}",
                design["design"].as_str().unwrap_or(""),
                design["title"].as_str().unwrap_or("")
            ),
        )?;
    }
    for slide in report["slides"].as_array().into_iter().flatten() {
        let now = slide["design_title"].as_str().unwrap_or("none");
        print(
            out,
            &format!(
                "\nSlide {} {:?} (now: {now})",
                slide["slide"].as_str().unwrap_or(""),
                slide["title"].as_str().unwrap_or("")
            ),
        )?;
        print(out, &format!("  fits: {}", texts(slide, "fits").join(", ")))?;
        // One line for each reason keeps a long list of designs readable.
        let mut reasons: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for item in slide["does_not_fit"].as_array().into_iter().flatten() {
            reasons
                .entry(item["reason"].as_str().unwrap_or(""))
                .or_default()
                .push(item["design"].as_str().unwrap_or(""));
        }
        for (reason, designs) in reasons {
            print(
                out,
                &format!("  does not fit ({reason}): {}", designs.join(", ")),
            )?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

pub(crate) fn run_set_design(
    course: &Path,
    slides: &[String],
    design: &str,
    keep_leftovers: bool,
    target: &Path,
    as_json: bool,
    out: &mut impl Write,
) -> Res<ExitCode> {
    check_course_output(course, target)?;
    let mut loaded = load_project_any(course)?;
    let mut session = Session::new(loaded.course);
    let mut params = json!({ "slides": slides, "design": design });
    if keep_leftovers && let Some(map) = params.as_object_mut() {
        map.insert("leftovers".to_owned(), json!("keep"));
    }
    let result = run_command(&mut session, &mut loaded.media, "slide.set_design", params)?;
    write_course_output(target, &session.course, &loaded.media)?;
    if as_json {
        print_json(out, &result)?;
    } else {
        for slide in result["slides"].as_array().into_iter().flatten() {
            let id = slide["slide"].as_str().unwrap_or("");
            print(out, &format!("{id}: {design}"))?;
            for (key, words) in [
                ("stayed", "left where it was"),
                ("removed", "decoration removed"),
                ("fitted_inside", "fitted inside its place"),
            ] {
                let objects = texts(slide, key);
                if !objects.is_empty() {
                    print(out, &format!("  {words}: {}", objects.join(", ")))?;
                }
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

// ---------------------------------------------------------------- theme packs

pub(crate) fn run_packs(as_json: bool, out: &mut impl Write) -> Res<ExitCode> {
    let list = Session::blank("")
        .execute("theme.pack_list", &json!({}))
        .map_err(|e| e.to_string())?;
    if as_json {
        print_json(out, &list)?;
        return Ok(ExitCode::SUCCESS);
    }
    for pack in list["packs"].as_array().into_iter().flatten() {
        let mut line = format!(
            "{}  {}",
            pack["key"].as_str().unwrap_or(""),
            pack["name"].as_str().unwrap_or("")
        );
        let variants = texts(pack, "variants");
        if !variants.is_empty() {
            line = format!("{line}  (colour variants: {})", variants.join(", "));
        }
        print(out, &line)?;
    }
    Ok(ExitCode::SUCCESS)
}

/// The command line's `apply-pack`.
pub(crate) struct ApplyPack {
    pub course: PathBuf,
    pub pack: String,
    pub variant: Option<String>,
    pub colors_only: bool,
    pub no_templates: bool,
    pub preview: bool,
    pub json: bool,
    pub out: Option<PathBuf>,
}

fn report_lines(report: &Json) -> Vec<String> {
    let mut lines = Vec::new();
    let number = |key: &str| report[key].as_u64().unwrap_or(0);
    lines.push(format!(
        "slides moved to the pack's designs: {}",
        report["slides_moved"].as_array().map_or(0, Vec::len)
    ));
    for kept in report["slides_kept"].as_array().into_iter().flatten() {
        lines.push(format!(
            "slide {} kept its layout: {}",
            kept["slide"].as_str().unwrap_or(""),
            kept["reason"].as_str().unwrap_or("")
        ));
    }
    for (key, words) in [
        ("designs_added", "designs added"),
        ("designs_updated", "designs updated"),
        ("designs_kept_edited", "designs you edited, kept"),
        ("designs_removed", "unused designs removed"),
        ("templates_added", "templates added"),
        ("templates_updated", "templates updated"),
        ("templates_kept_edited", "templates you edited, kept"),
        ("fonts_added", "fonts added"),
        ("fonts_missing", "fonts missing"),
        ("fitted_inside", "pictures fitted inside their place"),
    ] {
        // A family is listed once for each of its faces.
        let mut items = texts(report, key);
        items.dedup();
        if !items.is_empty() {
            lines.push(format!("{words}: {}", items.join(", ")));
        }
    }
    lines.push(format!("colours changed: {}", number("colors_changed")));
    if number("contrast_fixes") > 0 {
        lines.push(format!(
            "text colours changed to stay readable: {}",
            number("contrast_fixes")
        ));
    }
    lines
}

pub(crate) fn run_apply_pack(args: &ApplyPack, out: &mut impl Write) -> Res<ExitCode> {
    if args.preview && args.out.is_some() {
        return Err("--preview writes nothing, so leave out -o".to_owned());
    }
    let target = match &args.out {
        Some(target) => {
            check_course_output(&args.course, target)?;
            // The pack is an input too.
            if !args.pack.starts_with("builtin:") {
                refuse_input_as_output(Path::new(&args.pack), target)?;
            }
            Some(target)
        }
        None if args.preview => None,
        None => return Err("give -o <out>, or --preview".to_owned()),
    };
    let mut loaded = load_project_any(&args.course)?;
    let mut session = Session::new(loaded.course);
    let mut params = json!({ "pack": args.pack, "colors_only": args.colors_only });
    if let Some(map) = params.as_object_mut() {
        if let Some(variant) = &args.variant {
            map.insert("variant".to_owned(), json!(variant));
        }
        if args.no_templates {
            map.insert("templates".to_owned(), json!(false));
        }
    }
    let command = if args.preview {
        "theme.pack_preview"
    } else {
        "theme.apply_pack"
    };
    let report = run_command(&mut session, &mut loaded.media, command, params)?;
    if let Some(target) = target {
        write_course_output(target, &session.course, &loaded.media)?;
    }
    if args.json {
        print_json(out, &report)?;
    } else {
        if args.preview {
            print(out, "Preview only, nothing was changed.")?;
        }
        for line in report_lines(&report) {
            print(out, &line)?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

pub(crate) fn run_save_pack(
    course: &Path,
    target: &Path,
    words: &PackWords,
    as_json: bool,
    out: &mut impl Write,
) -> Res<ExitCode> {
    refuse_input_as_output(course, target)?;
    let loaded = load_project_any(course)?;
    let media: Vec<(&str, &[u8])> = loaded
        .media
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
        .collect();
    let saved = save_pack(&loaded.course, &media, words, target)?;
    if as_json {
        print_json(
            out,
            &json!({
                "path": target.to_string_lossy(),
                "id": saved.id,
                "name": saved.name,
                "left_out": saved.left_out,
                "standard_designs": saved.standard_designs,
            }),
        )?;
    } else {
        print(
            out,
            &format!("Saved theme pack {:?} to {}", saved.name, target.display()),
        )?;
        if saved.standard_designs {
            print(
                out,
                "The course had no slide master, so the standard designs went in.",
            )?;
        }
        for item in saved.left_out {
            print(out, &format!("left out: {item}"))?;
        }
    }
    Ok(ExitCode::SUCCESS)
}
