//! Autosave of the web editor in the browser's own storage (IndexedDB).
//!
//! While there are unsaved changes, the open course is written as a `.ccraft` every few
//! minutes under an id of this tab, and removed as soon as the course is saved or replaced.
//! A tab that closed or crashed leaves its record behind; the next start offers the newest
//! one. The store is bounded: one course of at most [`MAX_RECORD_BYTES`] per tab and
//! [`MAX_RECORDS`] courses in all.
//!
//! The rules are plain Rust, tested on every platform; only `store` touches the browser.

/// Largest course (its media and its text) kept in the browser.
pub const MAX_RECORD_BYTES: u64 = 64 * 1024 * 1024;

/// Most courses kept in the browser, this tab's included.
pub const MAX_RECORDS: usize = 3;

/// What is known about a stored course without reading it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AutosaveMeta {
    /// The tab that wrote it, which is also its key.
    pub id: String,
    /// The course title, for the question.
    pub title: String,
    /// The project file it was opened from or last downloaded as.
    #[serde(default)]
    pub file_name: Option<String>,
    /// When it was written, in milliseconds since 1970.
    pub saved_at_ms: u64,
}

/// Read stored descriptions, newest first. Unreadable ones are left out.
#[must_use]
pub fn newest_first(raw: &[String]) -> Vec<AutosaveMeta> {
    let mut metas: Vec<AutosaveMeta> = raw
        .iter()
        .filter_map(|text| serde_json::from_str(text).ok())
        .filter(|meta: &AutosaveMeta| !meta.id.is_empty())
        .collect();
    metas.sort_by(|a, b| {
        b.saved_at_ms
            .cmp(&a.saved_at_ms)
            .then_with(|| a.id.cmp(&b.id))
    });
    metas
}

/// The courses to remove so that at most [`MAX_RECORDS`] stay: the oldest, never `own`.
#[must_use]
pub fn to_prune(newest_first: &[AutosaveMeta], own: &str) -> Vec<String> {
    newest_first
        .iter()
        .filter(|meta| meta.id != own)
        .skip(MAX_RECORDS.saturating_sub(1))
        .map(|meta| meta.id.clone())
        .collect()
}

/// Whether media of these sizes, with the course text, may be kept in the browser.
#[must_use]
pub fn fits(sizes: impl IntoIterator<Item = usize>) -> bool {
    sizes
        .into_iter()
        .fold(0u64, |sum, size| sum.saturating_add(size as u64))
        <= MAX_RECORD_BYTES
}

/// Why the last autosave did not happen; each is told once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// The course is over [`MAX_RECORD_BYTES`].
    TooLarge,
    /// The browser refused, for example in a private window or with a full disk.
    Refused,
}

/// What is on the author's desk: which course, its revision and the stamp of text still
/// being typed. Two imported courses can have the same revision, so the course counts too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Content {
    /// `Editor::course_epoch`.
    pub epoch: u64,
    /// `Session::revision`.
    pub revision: u64,
    /// `Editor::pending_draft_stamp`.
    pub typing: Option<u64>,
}

/// The autosave interval kept in the browser, in minutes; `None` when there is none to read.
#[must_use]
pub fn saved_minutes(raw: Option<&str>) -> Option<u32> {
    raw?.trim().parse().ok()
}

/// What came of asking for a stored course.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Loaded {
    /// Its `.ccraft` bytes.
    Course(Vec<u8>),
    /// Another tab took it in the meantime.
    InUse,
    /// It was removed in the meantime.
    Gone,
    /// The browser refused.
    Failed(String),
}

/// What to do with a stored course that was asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Restore {
    /// Open these bytes in this tab.
    Open(Vec<u8>),
    /// The author went on working while it was read: keep both and ask again later.
    AskAgain,
    /// Nothing to open; say why.
    InUse,
    /// See [`Loaded::Gone`].
    Gone,
    /// See [`Loaded::Failed`].
    Failed(String),
}

/// Decide what to do with `loaded`, asked for when the desk held `asked`.
#[must_use]
pub fn restore(loaded: Loaded, asked: Content, now: Content) -> Restore {
    match loaded {
        Loaded::Course(_) if asked != now => Restore::AskAgain,
        Loaded::Course(bytes) => Restore::Open(bytes),
        Loaded::InUse => Restore::InUse,
        Loaded::Gone => Restore::Gone,
        Loaded::Failed(error) => Restore::Failed(error),
    }
}

/// When this tab writes and removes its record.
#[derive(Debug)]
pub struct WebAutosave {
    /// Key of this tab's record.
    pub id: String,
    /// The stored course the author is being asked about.
    pub offer: Option<AutosaveMeta>,
    /// The author is being asked whether to delete every stored course.
    pub confirm_clear: bool,
    /// The answer was yes: delete them once no write is running.
    clear: bool,
    /// A record of this tab may exist.
    stored: bool,
    /// The store is working: nothing else is asked of it until it answers.
    busy: bool,
    last: Option<Content>,
    due_at: Option<f64>,
    told: Option<Problem>,
}

impl WebAutosave {
    /// A tab with nothing stored yet.
    #[must_use]
    pub fn new(id: String) -> Self {
        Self {
            id,
            offer: None,
            confirm_clear: false,
            clear: false,
            stored: false,
            busy: false,
            last: None,
            due_at: None,
            told: None,
        }
    }

    /// Whether to write the course now. The wait starts with the first change that is not
    /// stored yet; `minutes` of 0 turns autosave off.
    pub fn take_due(&mut self, now: f64, minutes: u32, dirty: bool, content: Content) -> bool {
        let unsaved = dirty || content.typing.is_some();
        if minutes == 0 || !unsaved || self.last == Some(content) {
            self.due_at = None;
            return false;
        }
        let due_at = *self
            .due_at
            .get_or_insert(now + f64::from(minutes).max(1.0) * 60.0);
        if self.busy || now < due_at {
            return false;
        }
        self.due_at = None;
        true
    }

    /// Seconds until [`Self::take_due`] may answer yes, so an idle page wakes for it.
    #[must_use]
    pub fn wait(&self, now: f64) -> Option<f64> {
        self.due_at.map(|at| (at - now).max(1.0))
    }

    /// Whether to remove this tab's record: everything in it is saved or was given up.
    pub fn take_removal(&mut self, dirty: bool, typing: bool) -> bool {
        if dirty || typing || !self.stored || self.busy {
            return false;
        }
        self.stored = false;
        self.last = None;
        true
    }

    /// The stored course to ask about now. Work begun in this tab is never replaced by an
    /// old question: it waits until that work is saved. `asking` is another open question.
    #[must_use]
    pub fn may_offer(&self, asking: bool, dirty: bool, typing: bool) -> Option<&AutosaveMeta> {
        if asking || self.confirm_clear || self.clear || dirty || typing || self.busy {
            return None;
        }
        self.offer.as_ref()
    }

    /// Delete every stored course, now or when the running write has ended.
    pub fn clear_all(&mut self) {
        self.clear = true;
        self.offer = None;
    }

    /// Whether to delete every stored course now. This tab stores again only after its
    /// course changes.
    pub fn take_clear(&mut self) -> bool {
        if !self.clear || self.busy {
            return false;
        }
        self.clear = false;
        self.stored = false;
        self.due_at = None;
        true
    }

    /// The store could not delete the courses: this tab's own may still be there, so it is
    /// removed once its work is saved.
    pub fn clear_failed(&mut self) {
        self.stored = true;
    }

    /// The course is being written.
    pub fn writing(&mut self) {
        self.busy = true;
        // Even a failed write may have left something.
        self.stored = true;
    }

    /// The store answered a write of `content`.
    pub fn written(&mut self, content: Content) {
        self.busy = false;
        self.last = Some(content);
        self.told = None;
    }

    /// An autosave did not happen. Not tried again until the course changes; `true` when
    /// the author has not been told yet.
    pub fn failed(&mut self, content: Content, problem: Problem) -> bool {
        self.busy = false;
        self.last = Some(content);
        self.told.replace(problem) != Some(problem)
    }

    /// Go on under a restored record, so that it is replaced and not left behind.
    pub fn adopt(&mut self, id: String) {
        self.id = id;
        self.stored = true;
        self.last = None;
        self.due_at = None;
    }
}

/// An answer from the browser's storage.
#[cfg(target_arch = "wasm32")]
pub(crate) enum Msg {
    /// A course a closed tab left behind.
    Found(AutosaveMeta),
    /// A course the author wants back, asked for when the desk held the content. The lock
    /// keeps other tabs away from it until it is dropped.
    Loaded(AutosaveMeta, Content, Loaded, Option<store::Lock>),
    /// The course the author gave up is open in another tab, so it was left alone.
    NotDiscarded,
    /// Every stored course was deleted, or not.
    Cleared(Result<(), String>),
    /// A write ended.
    Written(Content, Result<(), String>),
}

#[cfg(target_arch = "wasm32")]
impl crate::EditorApp {
    fn web_content(&self) -> Content {
        Content {
            epoch: self.editor.course_epoch(),
            revision: self.editor.session.revision,
            typing: self.editor.pending_draft_stamp(),
        }
    }

    /// Whether the open course has changes that are not downloaded.
    fn web_course_dirty(&self) -> bool {
        self.editor.ui.has_loaded_course && self.web_unsaved.is_dirty(self.editor.session.revision)
    }

    /// Write or remove this tab's record when it is time, and take the store's answers.
    pub(crate) fn step_web_autosave(&mut self, ctx: &egui::Context) {
        use coursecraft_ui_egui::i18n::{ltr, translate_with};
        use coursecraft_ui_egui::tl;

        while let Ok(msg) = self.autosave_rx.try_recv() {
            match msg {
                Msg::Found(meta) => self.web_autosave.offer = Some(meta),
                Msg::Loaded(meta, asked, loaded, lock) => {
                    self.finish_web_restore(meta, asked, loaded, lock);
                }
                Msg::NotDiscarded => self.editor.set_status(tl!(
                    "Those unsaved changes are open in another tab, so they were left there."
                )),
                Msg::Cleared(Ok(())) => self
                    .editor
                    .set_status(tl!("Deleted the copies kept in this browser")),
                Msg::Cleared(Err(error)) => {
                    self.web_autosave.clear_failed();
                    self.editor.set_status(translate_with(
                        "Couldn't delete the copies: {error}",
                        &[("error", &ltr(&error))],
                    ));
                }
                Msg::Written(content, Ok(())) => self.web_autosave.written(content),
                Msg::Written(content, Err(error)) => {
                    if self.web_autosave.failed(content, Problem::Refused) {
                        self.editor.set_status(translate_with(
                            "This browser couldn't autosave: {error}. Save to download a copy.",
                            &[("error", &ltr(&error))],
                        ));
                    }
                }
            }
        }

        if self.web_autosave.take_clear() {
            store::clear(self.autosave_tx.clone(), ctx.clone());
        }
        let content = self.web_content();
        let dirty = self.web_course_dirty();
        if self
            .web_autosave
            .take_removal(dirty, content.typing.is_some())
        {
            store::remove(self.web_autosave.id.clone());
            return;
        }
        let now = ctx.input(|i| i.time);
        // Writing the file stops the page for a moment: never in the middle of a drag.
        if !ctx.input(|i| i.pointer.any_down())
            && self.web_autosave.take_due(
                now,
                self.editor.ui.prefs.autosave_minutes,
                dirty,
                content,
            )
        {
            self.write_web_autosave(content, ctx);
        }
        if let Some(wait) = self.web_autosave.wait(now) {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
        }
    }

    fn write_web_autosave(&mut self, content: Content, ctx: &egui::Context) {
        let media = self.editor.used_media();
        let bytes = if fits(media.iter().map(|(_, bytes)| bytes.len())) {
            coursecraft_format::save_project(&self.editor.course_for_autosave(), &media)
                .map_err(|e| e.to_string())
        } else {
            Ok(Vec::new())
        };
        match bytes {
            Ok(bytes) if !bytes.is_empty() && fits([bytes.len()]) => {
                let meta = AutosaveMeta {
                    id: self.web_autosave.id.clone(),
                    title: self.editor.session.course.title.clone(),
                    file_name: self.web_unsaved.file_name.clone(),
                    saved_at_ms: js_sys::Date::now().max(0.0) as u64,
                };
                self.web_autosave.writing();
                store::write(meta, bytes, content, self.autosave_tx.clone(), ctx.clone());
            }
            Ok(_) => {
                if self.web_autosave.failed(content, Problem::TooLarge) {
                    self.editor.set_status(coursecraft_ui_egui::tl!(
                        "This course is too large to autosave in the browser. Save to download a copy."
                    ));
                }
            }
            Err(error) => {
                let _ = self.autosave_tx.send(Msg::Written(content, Err(error)));
                ctx.request_repaint();
            }
        }
    }

    fn finish_web_restore(
        &mut self,
        meta: AutosaveMeta,
        asked: Content,
        loaded: Loaded,
        lock: Option<store::Lock>,
    ) {
        use coursecraft_ui_egui::i18n::{ltr, translate_with};
        use coursecraft_ui_egui::tl;

        let failed = |error: &str| {
            translate_with(
                "Couldn't restore the unsaved changes: {error}",
                &[("error", &ltr(error))],
            )
        };
        let bytes = match restore(loaded, asked, self.web_content()) {
            Restore::Open(bytes) => bytes,
            Restore::AskAgain => {
                self.web_autosave.offer = Some(meta);
                self.editor.set_status(tl!(
                    "Not restored, because you went on working. You will be asked again once this course is saved."
                ));
                return;
            }
            Restore::InUse => {
                self.editor.set_status(tl!(
                    "Those unsaved changes are open in another tab, so they were left there."
                ));
                return;
            }
            Restore::Gone => {
                self.editor.set_status(tl!(
                    "Those unsaved changes are no longer kept in this browser."
                ));
                return;
            }
            Restore::Failed(error) => {
                self.editor.set_status(failed(&error));
                return;
            }
        };
        match coursecraft_format::open_project(&bytes) {
            Ok(project) => {
                self.editor.replace_course(project.course);
                self.editor
                    .set_project_media(crate::into_arc_media(project.media));
                self.web_unsaved.mark_dirty_after_import();
                self.web_unsaved.file_name = meta.file_name;
                if let Some(lock) = lock {
                    lock.keep();
                }
                self.web_autosave.adopt(meta.id);
                self.editor.set_status(tl!("Restored from autosave"));
            }
            Err(error) => self.editor.set_status(failed(&error.to_string())),
        }
    }

    /// Ask what the web autosave needs to know: whether to delete the stored courses, and
    /// whether to restore the one a closed tab left behind. Escape asks about that one
    /// again at the next start.
    pub(crate) fn ask_web_restore(&mut self, ctx: &egui::Context) {
        use coursecraft_ui_egui::dialog::{Action, Actions, confirm_blocking};
        use coursecraft_ui_egui::i18n::{ltr, translate_with};
        use coursecraft_ui_egui::tl;

        let asking = self.web_unsaved.pending.is_some() || self.web_unsaved.show_download_notice;
        if self.web_autosave.confirm_clear && !asking {
            let answer = confirm_blocking(
                ctx,
                egui::Id::unique("web_clear_autosaves_modal"),
                tl!("Delete the autosaved copies?"),
                tl!(
                    "This deletes every unsaved course kept in this browser, also those of other open tabs. Another open tab stores its course again only after its next change. This can't be undone."
                ),
                Actions::cancel_and(tl!("Delete")),
            );
            if let Some(answer) = answer {
                self.web_autosave.confirm_clear = false;
                if matches!(answer, Action::Primary) {
                    self.web_autosave.clear_all();
                }
            }
            return;
        }
        let content = self.web_content();
        let Some(meta) = self
            .web_autosave
            .may_offer(asking, self.web_course_dirty(), content.typing.is_some())
            .cloned()
        else {
            return;
        };
        let message = translate_with(
            "“{name}” has unsaved changes from {time}, kept in this browser.",
            &[
                ("name", &ltr(&meta.title)),
                ("time", &ltr(&store::time_text(meta.saved_at_ms))),
            ],
        );
        let answer = confirm_blocking(
            ctx,
            egui::Id::unique("web_restore_autosave_modal"),
            tl!("Restore unsaved changes?"),
            &message,
            Actions::new().other(tl!("Discard")).primary(tl!("Restore")),
        );
        match answer {
            Some(Action::Primary) => {
                store::load(meta, content, self.autosave_tx.clone(), ctx.clone());
            }
            Some(Action::Other(_)) => {
                store::discard(meta.id, self.autosave_tx.clone(), ctx.clone());
            }
            Some(Action::Cancel) => {}
            None => return,
        }
        self.web_autosave.offer = None;
    }
}

/// The browser side: IndexedDB for the courses, Web Locks to tell a closed tab from a live one.
#[cfg(target_arch = "wasm32")]
pub(crate) mod store {
    use std::sync::mpsc::Sender;

    use eframe::wasm_bindgen::{JsCast as _, JsValue, closure::Closure};
    use wasm_bindgen_futures::{JsFuture, spawn_local};
    use web_sys::{IdbDatabase, IdbRequest, IdbTransaction, IdbTransactionMode};

    use super::{AutosaveMeta, Content, Loaded, Msg, newest_first, to_prune};

    const DATABASE: &str = "coursecraft-autosave";
    /// Descriptions ([`AutosaveMeta`] as JSON), so listing never reads a whole course.
    const META: &str = "meta";
    /// The `.ccraft` files.
    const DATA: &str = "data";

    /// A new id for this tab.
    pub(crate) fn new_id() -> String {
        format!(
            "{:.0}-{:.0}",
            js_sys::Date::now(),
            js_sys::Math::random() * 1e12
        )
    }

    /// A stored time in the computer's time zone.
    pub(crate) fn time_text(ms: u64) -> String {
        let date = js_sys::Date::new(&JsValue::from_f64(ms as f64));
        format!(
            "{}-{:02}-{:02} {:02}:{:02}",
            date.get_full_year(),
            date.get_month() + 1,
            date.get_date(),
            date.get_hours(),
            date.get_minutes()
        )
    }

    /// The lock of one record, held until it is dropped or, when kept, until the tab closes.
    /// It holds nothing in a browser without locks.
    pub(crate) struct Lock(Option<js_sys::Function>);

    impl Lock {
        /// Hold the lock for as long as the tab is open.
        pub(crate) fn keep(self) {
            std::mem::forget(self);
        }
    }

    impl Drop for Lock {
        fn drop(&mut self) {
            if let Some(release) = &self.0 {
                let _ = release.call0(&JsValue::UNDEFINED);
            }
        }
    }

    /// Hold this tab's own lock, so other tabs know its record is in use.
    pub(crate) fn hold(id: String) {
        spawn_local(async move {
            if let Some(lock) = try_lock(&id).await {
                lock.keep();
            }
        });
    }

    /// Look for a course left by a tab that is gone, newest first.
    pub(crate) fn find(own: String, tx: Sender<Msg>, ctx: egui::Context) {
        spawn_local(async move {
            let Ok(metas) = list().await else {
                return;
            };
            for meta in metas {
                if meta.id != own && try_lock(&meta.id).await.is_some() {
                    let _ = tx.send(Msg::Found(meta));
                    ctx.request_repaint();
                    return;
                }
            }
        });
    }

    /// Take one stored course for this tab and read it.
    pub(crate) fn load(meta: AutosaveMeta, asked: Content, tx: Sender<Msg>, ctx: egui::Context) {
        spawn_local(async move {
            let lock = try_lock(&meta.id).await;
            let loaded = if lock.is_none() {
                Loaded::InUse
            } else {
                match read(&meta.id).await {
                    Ok(Some(bytes)) => Loaded::Course(bytes),
                    Ok(None) => Loaded::Gone,
                    Err(error) => Loaded::Failed(text_of(&error)),
                }
            };
            let _ = tx.send(Msg::Loaded(meta, asked, loaded, lock));
            ctx.request_repaint();
        });
    }

    /// Remove a course the author gave up, unless another tab took it in the meantime.
    pub(crate) fn discard(id: String, tx: Sender<Msg>, ctx: egui::Context) {
        spawn_local(async move {
            if let Some(_lock) = try_lock(&id).await {
                let _ = delete(&id).await;
            } else {
                let _ = tx.send(Msg::NotDiscarded);
                ctx.request_repaint();
            }
        });
    }

    /// Delete every stored course, those of other tabs too.
    pub(crate) fn clear(tx: Sender<Msg>, ctx: egui::Context) {
        spawn_local(async move {
            let result = delete_all().await.map_err(|e| text_of(&e));
            let _ = tx.send(Msg::Cleared(result));
            ctx.request_repaint();
        });
    }

    /// Store one course and drop the oldest over the limit.
    pub(crate) fn write(
        meta: AutosaveMeta,
        bytes: Vec<u8>,
        content: Content,
        tx: Sender<Msg>,
        ctx: egui::Context,
    ) {
        spawn_local(async move {
            let result = put(&meta, &bytes).await;
            if result.is_ok()
                && let Ok(metas) = list().await
            {
                for id in to_prune(&metas, &meta.id) {
                    if let Some(_lock) = try_lock(&id).await {
                        let _ = delete(&id).await;
                    }
                }
            }
            let _ = tx.send(Msg::Written(content, result.map_err(|e| text_of(&e))));
            ctx.request_repaint();
        });
    }

    /// Remove one stored course. Best effort: what stays is offered again.
    pub(crate) fn remove(id: String) {
        spawn_local(async move {
            let _ = delete(&id).await;
        });
    }

    fn text_of(error: &JsValue) -> String {
        js_sys::Reflect::get(error, &JsValue::from_str("message"))
            .ok()
            .and_then(|m| m.as_string())
            .or_else(|| error.as_string())
            .unwrap_or_else(|| "browser storage".to_owned())
    }

    /// The end of a request as a future of its result.
    async fn done(request: &IdbRequest) -> Result<JsValue, JsValue> {
        let promise = js_sys::Promise::new(&mut |resolve, reject| {
            request.set_onsuccess(Some(&resolve));
            request.set_onerror(Some(&reject));
        });
        match JsFuture::from(promise).await {
            Ok(_event) => request.result(),
            Err(_event) => Err(request
                .error()
                .ok()
                .flatten()
                .map_or(JsValue::UNDEFINED, JsValue::from)),
        }
    }

    /// The end of a transaction: only then is the data on disk.
    async fn committed(transaction: &IdbTransaction) -> Result<(), JsValue> {
        let promise = js_sys::Promise::new(&mut |resolve, reject| {
            transaction.set_oncomplete(Some(&resolve));
            transaction.set_onabort(Some(&reject));
            transaction.set_onerror(Some(&reject));
        });
        match JsFuture::from(promise).await {
            Ok(_event) => Ok(()),
            Err(_event) => Err(transaction
                .error()
                .map_or(JsValue::UNDEFINED, JsValue::from)),
        }
    }

    async fn open() -> Result<IdbDatabase, JsValue> {
        let factory = web_sys::window()
            .ok_or(JsValue::UNDEFINED)?
            .indexed_db()?
            .ok_or(JsValue::UNDEFINED)?;
        let request = factory.open_with_u32(DATABASE, 1)?;
        let upgrading = request.clone();
        let upgrade = Closure::<dyn FnMut(JsValue)>::once_into_js(move |_event: JsValue| {
            if let Ok(database) = upgrading.result()
                && let Ok(database) = database.dyn_into::<IdbDatabase>()
            {
                let _ = database.create_object_store(META);
                let _ = database.create_object_store(DATA);
            }
        });
        request.set_onupgradeneeded(Some(upgrade.unchecked_ref()));
        done(&request).await?.dyn_into::<IdbDatabase>()
    }

    fn both(database: &IdbDatabase) -> Result<IdbTransaction, JsValue> {
        let stores = js_sys::Array::new();
        stores.push(&JsValue::from_str(META));
        stores.push(&JsValue::from_str(DATA));
        database.transaction_with_str_sequence_and_mode(&stores, IdbTransactionMode::Readwrite)
    }

    async fn put(meta: &AutosaveMeta, bytes: &[u8]) -> Result<(), JsValue> {
        let described =
            serde_json::to_string(meta).map_err(|e| JsValue::from_str(&e.to_string()))?;
        let database = open().await?;
        let transaction = both(&database)?;
        let key = JsValue::from_str(&meta.id);
        let data: JsValue = js_sys::Uint8Array::from(bytes).into();
        transaction.object_store(DATA)?.put_with_key(&data, &key)?;
        transaction
            .object_store(META)?
            .put_with_key(&JsValue::from_str(&described), &key)?;
        let result = committed(&transaction).await;
        database.close();
        result
    }

    async fn delete(id: &str) -> Result<(), JsValue> {
        let database = open().await?;
        let transaction = both(&database)?;
        let key = JsValue::from_str(id);
        transaction.object_store(DATA)?.delete(&key)?;
        transaction.object_store(META)?.delete(&key)?;
        let result = committed(&transaction).await;
        database.close();
        result
    }

    async fn delete_all() -> Result<(), JsValue> {
        let database = open().await?;
        let transaction = both(&database)?;
        transaction.object_store(DATA)?.clear()?;
        transaction.object_store(META)?.clear()?;
        let result = committed(&transaction).await;
        database.close();
        result
    }

    /// The bytes of one record, or `None` when there is no such record.
    async fn read(id: &str) -> Result<Option<Vec<u8>>, JsValue> {
        let database = open().await?;
        let request = database
            .transaction_with_str(DATA)?
            .object_store(DATA)?
            .get(&JsValue::from_str(id))?;
        let value = done(&request).await?;
        database.close();
        if value.is_undefined() {
            return Ok(None);
        }
        Ok(Some(value.dyn_into::<js_sys::Uint8Array>()?.to_vec()))
    }

    async fn list() -> Result<Vec<AutosaveMeta>, JsValue> {
        let database = open().await?;
        let request = database
            .transaction_with_str(META)?
            .object_store(META)?
            .get_all()?;
        let value = done(&request).await?;
        database.close();
        let raw: Vec<String> = js_sys::Array::from(&value)
            .iter()
            .filter_map(|v| v.as_string())
            .collect();
        Ok(newest_first(&raw))
    }

    /// `navigator.locks.request`, or `None` where the browser has no locks.
    fn request_lock(id: &str, options: &JsValue, callback: &JsValue) -> Option<js_sys::Promise> {
        let window = web_sys::window()?;
        let navigator =
            js_sys::Reflect::get(window.as_ref(), &JsValue::from_str("navigator")).ok()?;
        let locks = js_sys::Reflect::get(&navigator, &JsValue::from_str("locks")).ok()?;
        let request: js_sys::Function = js_sys::Reflect::get(&locks, &JsValue::from_str("request"))
            .ok()?
            .dyn_into()
            .ok()?;
        let arguments = js_sys::Array::new();
        arguments.push(&JsValue::from_str(&format!("coursecraft-autosave-{id}")));
        arguments.push(options);
        arguments.push(callback);
        request
            .apply(&locks, &arguments)
            .ok()?
            .dyn_into::<js_sys::Promise>()
            .ok()
    }

    /// Take the lock of a record if no open tab has it. A browser without locks cannot
    /// tell: then the record counts as free.
    async fn try_lock(id: &str) -> Option<Lock> {
        // The lock is held until this promise ends, which `release` makes it do.
        let mut release = None;
        let held = js_sys::Promise::new(&mut |resolve, _reject| release = Some(resolve));
        let mut tell = None;
        let answered = js_sys::Promise::new(&mut |resolve, _reject| tell = Some(resolve));
        let Some(tell) = tell else {
            return Some(Lock(None));
        };

        let options = js_sys::Object::new();
        let _ = js_sys::Reflect::set(&options, &JsValue::from_str("ifAvailable"), &JsValue::TRUE);
        let tell_lock = tell.clone();
        let callback = Closure::<dyn FnMut(JsValue) -> JsValue>::once_into_js(
            move |lock: JsValue| -> JsValue {
                let free = !lock.is_null();
                let _ = tell_lock.call1(&JsValue::UNDEFINED, &JsValue::from_bool(free));
                if free {
                    held.into()
                } else {
                    JsValue::UNDEFINED
                }
            },
        );
        let Some(request) = request_lock(id, &options.into(), &callback) else {
            return Some(Lock(None));
        };
        // A refused request never calls back: go on as in a browser without locks.
        spawn_local(async move {
            if JsFuture::from(request).await.is_err() {
                let _ = tell.call1(&JsValue::UNDEFINED, &JsValue::TRUE);
            }
        });
        let free = JsFuture::from(answered)
            .await
            .ok()
            .and_then(|free| free.as_bool())
            .unwrap_or(true);
        free.then(|| Lock(release))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        AutosaveMeta, Content, Loaded, MAX_RECORD_BYTES, MAX_RECORDS, Problem, Restore,
        WebAutosave, fits, newest_first, restore, saved_minutes, to_prune,
    };

    fn meta(id: &str, saved_at_ms: u64) -> AutosaveMeta {
        AutosaveMeta {
            id: id.to_owned(),
            title: "Course".to_owned(),
            file_name: None,
            saved_at_ms,
        }
    }

    fn at(revision: u64) -> Content {
        Content {
            epoch: 1,
            revision,
            typing: None,
        }
    }

    #[test]
    fn a_change_is_written_once_after_the_wait() {
        let mut tab = WebAutosave::new("tab".to_owned());
        assert!(!tab.take_due(0.0, 1, false, at(1)), "nothing unsaved");
        assert_eq!(tab.wait(0.0), None);
        assert!(!tab.take_due(10.0, 1, true, at(2)));
        assert_eq!(tab.wait(10.0), Some(60.0));
        // More changes do not push the save away.
        assert!(!tab.take_due(50.0, 1, true, at(3)));
        assert!(tab.take_due(70.0, 1, true, at(4)));
        tab.writing();
        tab.written(at(4));
        assert!(!tab.take_due(500.0, 1, true, at(4)), "already stored");
        assert_eq!(tab.wait(500.0), None);
        // Text being typed counts as a change, with the same revision.
        let typing = Content {
            epoch: 1,
            revision: 4,
            typing: Some(7),
        };
        assert!(!tab.take_due(500.0, 1, true, typing));
        assert!(tab.take_due(560.0, 1, true, typing));
    }

    #[test]
    fn another_course_with_the_same_revision_is_stored_too() {
        let mut tab = WebAutosave::new("tab".to_owned());
        tab.writing();
        tab.written(at(0));
        let second = Content { epoch: 2, ..at(0) };
        assert!(!tab.take_due(0.0, 1, true, second));
        assert!(tab.take_due(60.0, 1, true, second));
    }

    #[test]
    fn a_stored_course_is_opened_only_on_an_untouched_desk() {
        let course = || Loaded::Course(vec![1]);
        assert_eq!(restore(course(), at(3), at(3)), Restore::Open(vec![1]));
        assert_eq!(restore(course(), at(3), at(4)), Restore::AskAgain);
        let typing = Content {
            typing: Some(1),
            ..at(3)
        };
        assert_eq!(restore(course(), at(3), typing), Restore::AskAgain);
        let other = Content { epoch: 2, ..at(3) };
        assert_eq!(restore(course(), at(3), other), Restore::AskAgain);
        // Without a course there is nothing to ask again about.
        assert_eq!(restore(Loaded::InUse, at(3), at(4)), Restore::InUse);
        assert_eq!(restore(Loaded::Gone, at(3), at(4)), Restore::Gone);
        assert_eq!(
            restore(Loaded::Failed("disk".to_owned()), at(3), at(3)),
            Restore::Failed("disk".to_owned())
        );
    }

    #[test]
    fn the_question_waits_for_a_free_moment() {
        let mut tab = WebAutosave::new("tab".to_owned());
        assert_eq!(tab.may_offer(false, false, false), None);
        tab.offer = Some(meta("old", 1));
        assert_eq!(tab.may_offer(false, false, false), Some(&meta("old", 1)));
        assert_eq!(tab.may_offer(true, false, false), None, "another question");
        assert_eq!(tab.may_offer(false, true, false), None, "unsaved work");
        assert_eq!(tab.may_offer(false, false, true), None, "typing");
        tab.writing();
        assert_eq!(tab.may_offer(false, false, false), None, "a write runs");
        tab.written(at(1));
        tab.confirm_clear = true;
        assert_eq!(tab.may_offer(false, false, false), None, "about to delete");
    }

    #[test]
    fn deleting_the_copies_waits_for_a_write_and_forgets_the_offer() {
        let mut tab = WebAutosave::new("tab".to_owned());
        assert!(!tab.take_clear());
        tab.offer = Some(meta("old", 1));
        tab.writing();
        tab.clear_all();
        assert!(tab.offer.is_none());
        assert!(!tab.take_clear(), "the write would bring one back");
        tab.written(at(1));
        assert!(tab.take_clear());
        assert!(!tab.take_clear(), "once");
        assert!(!tab.take_removal(false, false), "nothing is stored");
        assert!(!tab.take_due(0.0, 1, true, at(1)), "until the next change");
        assert_eq!(tab.wait(0.0), None);
    }

    #[test]
    fn a_copy_that_could_not_be_deleted_is_removed_with_the_next_save() {
        let mut tab = WebAutosave::new("tab".to_owned());
        tab.writing();
        tab.written(at(1));
        tab.clear_all();
        assert!(tab.take_clear());
        tab.clear_failed();
        assert!(!tab.take_removal(true, false), "still unsaved");
        assert!(tab.take_removal(false, false), "saved: the old copy goes");
    }

    #[test]
    fn the_kept_interval_is_read_back_and_off_stays_off() {
        assert_eq!(saved_minutes(Some("0")), Some(0));
        assert_eq!(saved_minutes(Some(" 5 ")), Some(5));
        for bad in [
            None,
            Some(""),
            Some("-1"),
            Some("soon"),
            Some("99999999999"),
        ] {
            assert_eq!(saved_minutes(bad), None);
        }
    }

    #[test]
    fn autosave_can_be_off_and_never_runs_twice_at_once() {
        let mut tab = WebAutosave::new("tab".to_owned());
        assert!(!tab.take_due(0.0, 0, true, at(1)));
        assert!(!tab.take_due(9999.0, 0, true, at(1)));
        assert!(!tab.take_due(0.0, 1, true, at(1)));
        tab.writing();
        assert!(!tab.take_due(100.0, 1, true, at(2)), "one write is running");
        tab.written(at(1));
        assert!(tab.take_due(101.0, 1, true, at(2)));
    }

    #[test]
    fn the_record_goes_when_the_work_is_saved_and_not_before() {
        let mut tab = WebAutosave::new("tab".to_owned());
        assert!(!tab.take_removal(false, false), "nothing was stored");
        tab.writing();
        assert!(!tab.take_removal(false, false), "wait for the write");
        tab.written(at(1));
        assert!(!tab.take_removal(true, false));
        assert!(!tab.take_removal(false, true));
        assert!(tab.take_removal(false, false));
        assert!(!tab.take_removal(false, false), "once");
    }

    #[test]
    fn a_problem_is_told_once_until_a_save_works() {
        let mut tab = WebAutosave::new("tab".to_owned());
        assert!(tab.failed(at(1), Problem::TooLarge));
        assert!(!tab.failed(at(2), Problem::TooLarge));
        assert!(tab.failed(at(3), Problem::Refused));
        tab.written(at(4));
        assert!(tab.failed(at(5), Problem::Refused));
        assert!(!tab.take_due(0.0, 1, true, at(5)), "not tried again as is");
    }

    #[test]
    fn a_restored_record_is_taken_over() {
        let mut tab = WebAutosave::new("new".to_owned());
        tab.adopt("old".to_owned());
        assert_eq!(tab.id, "old");
        assert!(tab.offer.is_none());
        assert!(tab.take_removal(false, false), "saving removes it");
    }

    #[test]
    fn the_newest_readable_course_comes_first() {
        let raw = vec![
            serde_json::to_string(&meta("a", 5)).expect("json"),
            "{broken".to_owned(),
            r#"{"id":"","title":"x","saved_at_ms":99}"#.to_owned(),
            r#"{"id":"b","title":"x","saved_at_ms":9,"later":true}"#.to_owned(),
            r#"{"id":"c","title":"x","saved_at_ms":-1}"#.to_owned(),
        ];
        let ids: Vec<String> = newest_first(&raw).into_iter().map(|m| m.id).collect();
        assert_eq!(ids, ["b", "a"]);
    }

    #[test]
    fn the_store_stays_bounded_and_keeps_this_tab() {
        let metas: Vec<AutosaveMeta> = (0..6).map(|n| meta(&format!("t{n}"), 100 - n)).collect();
        assert_eq!(to_prune(&metas, "t5"), ["t2", "t3", "t4"]);
        assert_eq!(to_prune(&metas, "t0"), ["t3", "t4", "t5"]);
        assert!(to_prune(&metas[..MAX_RECORDS], "t0").is_empty());

        assert!(fits([MAX_RECORD_BYTES as usize]));
        assert!(!fits([MAX_RECORD_BYTES as usize, 1]));
        assert!(!fits([usize::MAX, usize::MAX]));
    }
}
