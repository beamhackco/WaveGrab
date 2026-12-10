//! The window: link box, quality settings, and the list of tracks with draggable waveforms.

use crate::dragout::{self, DragResult};
use crate::i18n::{self, Lang, t, tf};
use crate::library::{self, Entry};
use crate::music::{self, Music};
use crate::pipeline::{self, JobEvent, JobSpec, Stage};
use crate::player::AudioPlayer;
use crate::resolve::{self, Item, ItemSource};
use crate::settings::{CookieBrowser, Format, Mp3Quality, OutputOptions, SampleRate, Settings, WavDepth};
use crate::tools::{self, Mp3Encoder, Tools};
use crate::util;
use crate::waveform::{self, Peaks};
use crate::ytmusic::{self, Candidate};
use eframe::egui::{
    self, Align, Align2, Color32, FontFamily, FontId, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, TextStyle, Theme, pos2, vec2,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

// ---------------------------------------------------------------- look

const BG: Color32 = Color32::from_rgb(14, 16, 20);
const PANEL: Color32 = Color32::from_rgb(20, 23, 28);
const CARD: Color32 = Color32::from_rgb(26, 30, 37);
const CARD_LINE: Color32 = Color32::from_rgb(38, 43, 52);
const WAVE_BG: Color32 = Color32::from_rgb(16, 19, 24);
const TEXT: Color32 = Color32::from_rgb(234, 237, 242);
const MUTED: Color32 = Color32::from_rgb(138, 146, 158);
// Loki green: the lightning on the season 2 poster, the emerald of the throne, and the
// gold of the horns for warnings.
const ACCENT: Color32 = Color32::from_rgb(86, 218, 111);
const WAVE: Color32 = Color32::from_rgb(30, 181, 85);
const WAVE_PLAYED: Color32 = Color32::from_rgb(155, 234, 148);
const WARN: Color32 = Color32::from_rgb(232, 192, 96);
const DANGER: Color32 = Color32::from_rgb(255, 112, 112);
const GOOD: Color32 = Color32::from_rgb(122, 222, 146);
const SPOTIFY: Color32 = Color32::from_rgb(30, 215, 96);

fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn setup_style(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let dir = PathBuf::from(std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into())).join("Fonts");
    let mut load = |name: &str, file: &str| -> bool {
        match std::fs::read(dir.join(file)) {
            Ok(bytes) => {
                fonts.font_data.insert(name.into(), Arc::new(egui::FontData::from_owned(bytes)));
                true
            }
            Err(_) => false,
        }
    };
    let has_ui = load("segoeui", "segoeui.ttf");
    let has_bold = load("seguisb", "seguisb.ttf");
    let has_thai_bold = load("leelauib", "LeelaUIb.ttf");
    // Fallbacks so Thai, Chinese, Japanese and Korean titles render.
    let fallbacks: Vec<&str> = [
        ("seguisym", "seguisym.ttf"),
        ("leelawui", "LeelawUI.ttf"),
        ("msyh", "msyh.ttc"),
        ("yugoth", "YuGothM.ttc"),
        ("malgun", "malgun.ttf"),
        ("nirmala", "Nirmala.ttc"),
    ]
    .into_iter()
    .filter(|(n, f)| load(n, f))
    .map(|(n, _)| n)
    .collect();

    let prop = fonts.families.entry(FontFamily::Proportional).or_default();
    if has_ui {
        prop.insert(0, "segoeui".into());
    }
    prop.extend(fallbacks.iter().map(|s| s.to_string()));
    let prop_list = prop.clone();
    let mut bold_list = prop_list.clone();
    if has_thai_bold {
        bold_list.insert(0, "leelauib".into());
    }
    if has_bold {
        bold_list.insert(0, "seguisb".into());
    }
    fonts.families.insert(bold(), bold_list);
    let mono = fonts.families.entry(FontFamily::Monospace).or_default();
    mono.extend(fallbacks.iter().map(|s| s.to_string()));
    ctx.set_fonts(fonts);

    ctx.set_theme(Theme::Dark);
    ctx.style_mut_of(Theme::Dark, |s| {
        s.text_styles = [
            (TextStyle::Heading, FontId::new(21.0, bold())),
            (TextStyle::Body, FontId::proportional(14.0)),
            (TextStyle::Button, FontId::proportional(14.0)),
            (TextStyle::Small, FontId::proportional(11.5)),
            (TextStyle::Monospace, FontId::monospace(13.0)),
        ]
        .into();
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.button_padding = vec2(10.0, 5.0);
        s.spacing.interact_size.y = 28.0;
        let v = &mut s.visuals;
        v.panel_fill = BG;
        v.window_fill = PANEL;
        v.extreme_bg_color = Color32::from_rgb(11, 13, 16);
        v.faint_bg_color = CARD;
        v.override_text_color = Some(TEXT);
        v.selection.bg_fill = ACCENT.gamma_multiply(0.55);
        v.selection.stroke = Stroke::new(1.0, ACCENT);
        v.hyperlink_color = ACCENT;
        let r = 8;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, CARD_LINE);
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(36, 41, 50);
        v.widgets.inactive.bg_fill = Color32::from_rgb(36, 41, 50);
        v.widgets.inactive.corner_radius = r.into();
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(48, 54, 65);
        v.widgets.hovered.bg_fill = Color32::from_rgb(48, 54, 65);
        v.widgets.hovered.corner_radius = r.into();
        v.widgets.active.weak_bg_fill = Color32::from_rgb(58, 65, 78);
        v.widgets.active.corner_radius = r.into();
        v.widgets.open.corner_radius = r.into();
    });
}

// ---------------------------------------------------------------- state

/// How many search results the list under the link box shows.
pub const SEARCH_ROWS: usize = 6;

enum Msg {
    Search { seq: u64, key: (String, bool), result: Result<Vec<Candidate>, String> },
    Thumb(String, Option<egui::ColorImage>),
    Resolved { batch: u64, items: Vec<Item>, opts: OutputOptions },
    ResolveFailed { batch: u64, input: String, error: String },
    Job(u64, JobEvent),
    Peaks(u64, Result<Arc<Peaks>, String>),
    Music(u64, Music),
    ToolsDetected(Tools),
    ToolsProgress(String, Option<f32>),
    ToolsFinished(Result<String, String>),
    YtdlpUpdated(Result<String, String>),
}

struct Job {
    id: u64,
    item: Item,
    opts: Option<OutputOptions>,
    format_desc: String,
    title: String,
    artist: String,
    stage: Stage,
    progress: Option<f32>,
    source_desc: Option<String>,
    matched: Option<String>,
    low_confidence: bool,
    duration: Option<f64>,
    path: Option<PathBuf>,
    peaks: Option<Arc<Peaks>>,
    peaks_error: Option<String>,
    music: Option<Music>,
    error: Option<String>,
    cancel: Arc<AtomicBool>,
    selection: Option<(f64, f64)>,
    sel_anchor: Option<f64>,
    /// Plain drags select instead of dragging the whole file out.
    slice_mode: bool,
    wave_cache: Option<(usize, Vec<(f32, f32, f32)>)>,
}

impl Job {
    fn new(id: u64, item: Item, opts: OutputOptions) -> Job {
        Job {
            id,
            title: item.title.clone(),
            artist: item.artist.clone(),
            duration: item.duration,
            item,
            opts: Some(opts),
            format_desc: opts.describe(),
            stage: Stage::Queued,
            progress: None,
            source_desc: None,
            matched: None,
            low_confidence: false,
            path: None,
            peaks: None,
            peaks_error: None,
            music: None,
            error: None,
            cancel: Arc::new(AtomicBool::new(false)),
            selection: None,
            sel_anchor: None,
            slice_mode: false,
            wave_cache: None,
        }
    }

    fn from_library(id: u64, e: &Entry) -> Job {
        let item = Item {
            title: e.title.clone(),
            artist: e.artist.clone(),
            album: None,
            duration: None,
            cover_url: None,
            source: ItemSource::Url(e.origin.clone()),
            origin: e.origin.clone(),
        };
        Job {
            id,
            title: e.title.clone(),
            artist: e.artist.clone(),
            item,
            opts: None,
            format_desc: e.format_desc.clone(),
            stage: Stage::Done,
            progress: None,
            source_desc: e.source_desc.clone(),
            matched: e.matched.clone(),
            low_confidence: false,
            duration: None,
            path: Some(e.path.clone()),
            peaks: None,
            peaks_error: None,
            music: e.music.clone(),
            error: None,
            cancel: Arc::new(AtomicBool::new(false)),
            selection: None,
            sel_anchor: None,
            slice_mode: false,
            wave_cache: None,
        }
    }

    /// Bit depth for slices cut from this track: the same as the file, float for MP3.
    fn slice_depth(&self) -> WavDepth {
        if self.format_desc.contains("16-bit") {
            WavDepth::Int16
        } else if self.format_desc.contains("24-bit") {
            WavDepth::Int24
        } else {
            WavDepth::Float32
        }
    }

    fn file_name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

/// Live song search: typing a song name lists matching songs with their artists.
struct SongSearch {
    /// What the link box holds, when it's a song name rather than links.
    query: Option<String>,
    edited: Instant,
    videos: bool,
    /// The query and tab the list was fetched for (or is being fetched for).
    asked: Option<(String, bool)>,
    seq: u64,
    loading: bool,
    results: Vec<Candidate>,
    error: Option<String>,
    /// Row that Enter downloads; moved with the arrow keys.
    highlight: usize,
    /// Esc or ✕ hides the list until the text changes.
    hidden: bool,
    /// Recent lists by (query, videos tab). YouTube reorders results between requests,
    /// so switching tabs or deleting a letter shows the same list as before.
    cache: Vec<((String, bool), Vec<Candidate>)>,
}

/// A search-list picture, by URL. Kept for the session so a list shows its covers at once
/// the next time.
enum Thumb {
    Loading,
    Ready(egui::TextureHandle),
    Failed,
}

enum Action {
    TogglePlay(u64),
    PlayFrom(u64, f64),
    DragOut(u64, Option<(f64, f64)>),
    Remove(u64),
    Cancel(u64),
    Retry(u64),
    /// Multiply the tempo, for when it was found at half or double speed, or off by a third.
    ScaleBpm(u64, f32),
    ShowInFolder(PathBuf),
    CopyPath(PathBuf),
    Open(String),
}

pub struct WaveGrabApp {
    settings: Settings,
    saved_settings: Settings,
    tools: Arc<Tools>,
    tools_task: Option<(String, Option<f32>)>,
    auto_update_done: bool,
    input: String,
    jobs: Vec<Job>,
    library: Vec<Entry>,
    next_id: u64,
    tx: mpsc::Sender<Msg>,
    rx: mpsc::Receiver<Msg>,
    ctx: egui::Context,
    player: AudioPlayer,
    resolving: Vec<(u64, String)>,
    status: Option<(String, bool, Instant)>,
    pending_drag: Option<PathBuf>,
    inject_release: Option<Pos2>,
    hwnd: Option<isize>,
    show_settings: bool,
    /// Volume to go back to when unmuting.
    unmute_volume: Option<f32>,
    icons_set: bool,
    search: SongSearch,
    link_id: Option<egui::Id>,
    thumbs: HashMap<String, Thumb>,
    /// The app icon, drawn in the header.
    logo: egui::TextureHandle,
}

impl WaveGrabApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_style(&cc.egui_ctx);
        let (tx, rx) = mpsc::channel();
        let settings = Settings::load();
        let preview_volume = settings.preview_volume;
        let library = library::load();
        let mut app = WaveGrabApp {
            saved_settings: settings.clone(),
            settings,
            tools: Arc::new(Tools::default()),
            tools_task: None,
            auto_update_done: false,
            input: String::new(),
            jobs: Vec::new(),
            library,
            next_id: 1,
            tx,
            rx,
            ctx: cc.egui_ctx.clone(),
            player: AudioPlayer::new(preview_volume),
            resolving: Vec::new(),
            status: None,
            pending_drag: None,
            inject_release: None,
            hwnd: None,
            show_settings: false,
            unmute_volume: None,
            icons_set: false,
            search: SongSearch {
                query: None,
                edited: Instant::now(),
                videos: false,
                asked: None,
                seq: 0,
                loading: false,
                results: Vec::new(),
                error: None,
                highlight: 0,
                hidden: false,
                cache: Vec::new(),
            },
            link_id: None,
            thumbs: HashMap::new(),
            logo: {
                let icon = crate::icon();
                let img = egui::ColorImage::from_rgba_unmultiplied([icon.width as usize, icon.height as usize], &icon.rgba);
                cc.egui_ctx.load_texture("logo", img, egui::TextureOptions::LINEAR)
            },
        };

        // Earlier downloads, with their waveforms computed in the background.
        let mut to_analyze = Vec::new();
        for e in app.library.clone() {
            let id = app.alloc_id();
            to_analyze.push((id, e.path.clone(), e.music.is_none()));
            app.jobs.push(Job::from_library(id, &e));
        }
        let (tx2, ctx2) = (app.tx.clone(), app.ctx.clone());
        thread::spawn(move || {
            for (id, path, _) in &to_analyze {
                let r = waveform::analyze(path).map(|(p, _)| Arc::new(p));
                let _ = tx2.send(Msg::Peaks(*id, r));
                ctx2.request_repaint();
            }
            // Tempo and key for tracks from before WaveGrab found them. Slower, so this
            // waits until every waveform is drawn.
            for (id, path, _) in to_analyze.iter().filter(|(_, _, missing)| *missing) {
                if let Ok((p, mono)) = waveform::analyze(path) {
                    let _ = tx2.send(Msg::Music(*id, music::detect(&mono, p.sample_rate)));
                    ctx2.request_repaint();
                }
            }
        });
        app.detect_tools();
        app
    }

    fn alloc_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    fn send(&self) -> impl Fn(Msg) + Send + 'static {
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        move |m| {
            let _ = tx.send(m);
            ctx.request_repaint();
        }
    }

    fn detect_tools(&self) {
        let send = self.send();
        thread::spawn(move || send(Msg::ToolsDetected(Tools::detect())));
    }

    fn set_status(&mut self, text: impl Into<String>, error: bool) {
        self.status = Some((text.into(), error, Instant::now()));
    }

    // ------------------------------------------------------------ messages & scheduling

    fn drain(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Thumb(url, img) => {
                    let thumb = match img {
                        Some(img) => Thumb::Ready(self.ctx.load_texture(format!("thumb {url}"), img, egui::TextureOptions::LINEAR)),
                        None => Thumb::Failed,
                    };
                    self.thumbs.insert(url, thumb);
                }
                Msg::Search { seq, key, result } => {
                    let s = &mut self.search;
                    if seq == s.seq {
                        s.loading = false;
                        s.highlight = 0;
                        match result {
                            Ok(mut r) => {
                                r.truncate(SEARCH_ROWS);
                                s.cache.retain(|(k, _)| *k != key);
                                s.cache.push((key, r.clone()));
                                if s.cache.len() > 20 {
                                    s.cache.remove(0);
                                }
                                s.results = r;
                                s.error = None;
                            }
                            Err(e) => {
                                s.results.clear();
                                s.error = Some(e);
                            }
                        }
                    }
                }
                Msg::ToolsDetected(t) => {
                    self.tools = Arc::new(t);
                    self.maybe_auto_update();
                }
                Msg::ToolsProgress(m, f) => self.tools_task = Some((m, f)),
                Msg::ToolsFinished(r) => {
                    self.tools_task = None;
                    match r {
                        Ok(m) => self.set_status(m, false),
                        Err(e) => self.set_status(tf(format!("Tool install failed: {e}"), format!("ติดตั้งเครื่องมือไม่สำเร็จ: {e}")), true),
                    }
                    self.detect_tools();
                }
                Msg::YtdlpUpdated(r) => {
                    self.tools_task = None;
                    match r {
                        Ok(m) => {
                            self.settings.last_ytdlp_update = util::now_unix();
                            self.set_status(format!("yt-dlp: {m}"), false);
                        }
                        Err(e) => self.set_status(tf(format!("yt-dlp update failed: {e}"), format!("อัปเดต yt-dlp ไม่สำเร็จ: {e}")), true),
                    }
                    self.detect_tools();
                }
                Msg::Resolved { batch, items, opts } => {
                    self.resolving.retain(|(b, _)| *b != batch);
                    let n = items.len();
                    for (k, item) in items.into_iter().enumerate() {
                        let id = self.alloc_id();
                        self.jobs.insert(k, Job::new(id, item, opts));
                    }
                    if n > 1 {
                        self.set_status(tf(format!("Added {n} tracks"), format!("เพิ่ม {n} เพลงแล้ว")), false);
                    }
                }
                Msg::ResolveFailed { batch, input, error } => {
                    self.resolving.retain(|(b, _)| *b != batch);
                    self.set_status(tf(format!("Couldn't read {input}: {error}"), format!("อ่าน {input} ไม่ได้: {error}")), true);
                }
                Msg::Peaks(id, r) => {
                    if let Some(j) = self.jobs.iter_mut().find(|j| j.id == id) {
                        match r {
                            Ok(p) => {
                                j.duration = Some(p.duration);
                                j.peaks = Some(p);
                                j.wave_cache = None;
                            }
                            Err(e) => j.peaks_error = Some(e),
                        }
                    }
                }
                Msg::Music(id, m) => self.set_music(id, m),
                Msg::Job(id, ev) => self.on_job_event(id, ev),
            }
        }
    }

    fn set_music(&mut self, id: u64, m: Music) {
        let Some(j) = self.jobs.iter_mut().find(|j| j.id == id) else { return };
        j.music = Some(m.clone());
        if let Some(e) = self.library.iter_mut().find(|e| Some(&e.path) == j.path.as_ref()) {
            e.music = Some(m);
            library::save(&self.library);
        }
    }

    fn on_job_event(&mut self, id: u64, ev: JobEvent) {
        if let JobEvent::Music(m) = ev {
            return self.set_music(id, m);
        }
        let Some(j) = self.jobs.iter_mut().find(|j| j.id == id) else { return };
        match ev {
            JobEvent::Stage(s, p) => {
                j.stage = s;
                j.progress = p;
            }
            JobEvent::Meta { title, artist, source_desc, matched, low_confidence, duration } => {
                if let Some(t) = title.filter(|t| !t.is_empty()) {
                    j.title = t;
                }
                if let Some(a) = artist {
                    j.artist = a;
                }
                if source_desc.is_some() {
                    j.source_desc = source_desc;
                }
                if matched.is_some() {
                    j.matched = matched;
                    j.low_confidence = low_confidence;
                }
                if duration.is_some() {
                    j.duration = duration;
                }
            }
            JobEvent::Done { path, peaks } => {
                j.stage = Stage::Done;
                j.progress = None;
                match peaks {
                    Ok(p) => {
                        j.duration = Some(p.duration);
                        j.peaks = Some(p);
                    }
                    Err(e) => j.peaks_error = Some(e),
                }
                j.path = Some(path.clone());
                let entry = Entry {
                    title: j.title.clone(),
                    artist: j.artist.clone(),
                    path,
                    origin: j.item.origin.clone(),
                    format_desc: j.format_desc.clone(),
                    source_desc: j.source_desc.clone(),
                    matched: j.matched.clone(),
                    added: util::now_unix(),
                    music: None,
                };
                self.library.retain(|e| e.path != entry.path);
                self.library.insert(0, entry);
                library::save(&self.library);
            }
            JobEvent::Music(_) => unreachable!("handled above"),
            JobEvent::Failed(e) => {
                j.stage = Stage::Failed;
                j.error = Some(e);
            }
        }
    }

    fn schedule(&mut self) {
        if !self.tools.ready() || self.tools_task.is_some() {
            return;
        }
        let mut active = self.jobs.iter().filter(|j| j.stage.is_active()).count();
        // The list is newest-first; start the oldest waiting job first.
        for i in (0..self.jobs.len()).rev() {
            if active >= self.settings.parallel.max(1) {
                break;
            }
            if self.jobs[i].stage == Stage::Queued {
                self.start_job(i);
                active += 1;
            }
        }
    }

    fn start_job(&mut self, idx: usize) {
        let job = &mut self.jobs[idx];
        let Some(opts) = job.opts else { return };
        job.stage = match job.item.source {
            ItemSource::Match { .. } => Stage::Matching,
            ItemSource::Url(_) | ItemSource::Picked { .. } => Stage::Downloading,
        };
        job.progress = None;
        job.error = None;
        job.cancel = Arc::new(AtomicBool::new(false));
        let spec = JobSpec {
            item: job.item.clone(),
            opts,
            out_dir: self.settings.output_dir.clone(),
            cookies: self.settings.cookies,
            embed_cover: self.settings.embed_cover,
        };
        let (tools, cancel, id) = (self.tools.clone(), job.cancel.clone(), job.id);
        let send = self.send();
        thread::spawn(move || {
            pipeline::run(spec, tools, cancel, &|ev| send(Msg::Job(id, ev)));
        });
    }

    fn submit(&mut self) {
        let inputs = resolve::split_inputs(&self.input);
        if inputs.is_empty() {
            return;
        }
        self.input.clear();
        let opts = self.settings.output_options();
        for input in inputs {
            let batch = self.alloc_id();
            let label = match &input {
                resolve::Input::Spotify { link, .. } => link.clone(),
                resolve::Input::Url(u) => u.clone(),
                resolve::Input::Search(q) => format!("\"{q}\""),
            };
            self.resolving.push((batch, label.clone()));
            let tools = self.tools.clone();
            let send = self.send();
            thread::spawn(move || match resolve::resolve(&input, &tools) {
                Ok(items) => send(Msg::Resolved { batch, items, opts }),
                Err(error) => send(Msg::ResolveFailed { batch, input: label, error }),
            });
        }
    }

    /// Search YouTube Music for what's typed, once typing pauses.
    fn update_search(&mut self) {
        let query = match resolve::split_inputs(&self.input).as_slice() {
            [resolve::Input::Search(q)] if q.chars().count() >= 2 => Some(q.clone()),
            _ => None,
        };
        let s = &mut self.search;
        if query != s.query {
            s.query = query;
            s.edited = Instant::now();
            s.hidden = false;
            if s.query.is_none() {
                s.asked = None;
                s.loading = false;
                s.results.clear();
                s.error = None;
            }
        }
        let Some(q) = s.query.clone() else { return };
        let key = (q.clone(), s.videos);
        if s.asked.as_ref() == Some(&key) {
            return;
        }
        if let Some((_, r)) = s.cache.iter().find(|(k, _)| *k == key) {
            s.results = r.clone();
            s.asked = Some(key);
            s.seq += 1; // drop any answer still on its way
            s.loading = false;
            s.error = None;
            s.highlight = 0;
            return;
        }
        let wait = Duration::from_millis(350).saturating_sub(s.edited.elapsed());
        if !wait.is_zero() {
            self.ctx.request_repaint_after(wait);
            return;
        }
        s.asked = Some(key.clone());
        s.seq += 1;
        s.loading = true;
        s.error = None;
        let (seq, songs) = (s.seq, !s.videos);
        let send = self.send();
        thread::spawn(move || send(Msg::Search { seq, key, result: ytmusic::search(&q, songs) }));
    }

    /// Start downloading the list pictures that aren't loaded yet.
    fn request_thumbs(&mut self) {
        let urls: Vec<String> = self.search.results.iter().filter_map(|c| c.list_thumb.clone()).collect();
        for url in urls {
            if self.thumbs.contains_key(&url) {
                continue;
            }
            if self.thumbs.len() > 300 {
                self.thumbs.clear();
            }
            self.thumbs.insert(url.clone(), Thumb::Loading);
            let send = self.send();
            thread::spawn(move || {
                let img = fetch_thumb(&url);
                send(Msg::Thumb(url, img));
            });
        }
    }

    fn search_open(&self) -> bool {
        let s = &self.search;
        s.query.is_some() && s.asked.is_some() && !s.hidden
    }

    /// The row Enter and Grab download: only when the list is up to date with the box.
    fn search_pick_ready(&self) -> Option<usize> {
        let s = &self.search;
        let current = s.query.as_ref().is_some_and(|q| s.asked.as_ref() == Some(&(q.clone(), s.videos)));
        (self.search_open() && current && !s.loading && !s.results.is_empty()).then_some(s.highlight)
    }

    /// Queue a search result exactly as listed (no further matching).
    fn pick(&mut self, idx: usize) {
        let Some(c) = self.search.results.get(idx).cloned() else { return };
        let id = self.alloc_id();
        let opts = self.settings.output_options();
        self.jobs.insert(0, Job::new(id, Item::from_candidate(&c), opts));
        self.input.clear();
    }

    /// Put the clipboard's text into the link box. `replace` swaps out what's there;
    /// otherwise it's added after it (several links can be grabbed at once).
    fn paste_link(&mut self, replace: bool, then_grab: bool) {
        let text = match arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
            Ok(t) => t.split_whitespace().collect::<Vec<_>>().join(" "),
            Err(_) => {
                self.set_status(t("The clipboard has no text to paste", "คลิปบอร์ดไม่มีข้อความให้วาง"), true);
                return;
            }
        };
        if text.is_empty() {
            self.set_status(t("The clipboard is empty", "คลิปบอร์ดว่างอยู่"), true);
            return;
        }
        if replace || self.input.trim().is_empty() {
            self.input = text;
        } else {
            self.input = format!("{} {}", self.input.trim_end(), text);
        }
        if then_grab {
            self.submit();
        }
    }

    fn install_tools(&mut self) {
        let missing = self.tools.missing();
        if missing.is_empty() || self.tools_task.is_some() {
            return;
        }
        self.tools_task = Some((t("Starting…", "กำลังเริ่ม…").into(), None));
        let send = self.send();
        thread::spawn(move || {
            let progress = |m: String, f: Option<f32>| send(Msg::ToolsProgress(m, f));
            let r = tools::install(&missing, &progress);
            let names: Vec<&str> = missing.iter().map(|m| m.label()).collect();
            let names = names.join(", ");
            send(Msg::ToolsFinished(r.map(|_| tf(format!("Installed {names}"), format!("ติดตั้ง {names} แล้ว")))));
        });
    }

    fn update_ytdlp(&mut self) {
        if self.tools_task.is_some() || self.tools.ytdlp.is_none() {
            return;
        }
        self.tools_task = Some((t("Updating yt-dlp…", "กำลังอัปเดต yt-dlp…").into(), None));
        let tools = self.tools.clone();
        let send = self.send();
        thread::spawn(move || send(Msg::YtdlpUpdated(tools::update_ytdlp(&tools))));
    }

    fn maybe_auto_update(&mut self) {
        if self.auto_update_done || !self.settings.auto_update_ytdlp || !self.tools.ytdlp_is_ours() {
            return;
        }
        self.auto_update_done = true;
        if util::now_unix().saturating_sub(self.settings.last_ytdlp_update) > 3 * 86_400 {
            self.update_ytdlp();
        }
    }

    // ------------------------------------------------------------ actions

    fn apply(&mut self, ctx: &egui::Context, actions: Vec<Action>) {
        for a in actions {
            match a {
                Action::TogglePlay(id) => {
                    if self.player.current == Some(id) {
                        self.player.toggle_pause();
                    } else if let Some(j) = self.jobs.iter().find(|j| j.id == id) {
                        let from = j.selection.map(|s| s.0).unwrap_or(0.0);
                        if let Some(p) = j.path.clone()
                            && let Err(e) = self.player.play(id, &p, from) {
                                self.set_status(e, true);
                            }
                    }
                }
                Action::PlayFrom(id, t) => {
                    if self.player.current == Some(id) {
                        self.player.seek(t);
                        if self.player.is_paused() {
                            self.player.toggle_pause();
                        }
                    } else if let Some(p) = self.jobs.iter().find(|j| j.id == id).and_then(|j| j.path.clone())
                        && let Err(e) = self.player.play(id, &p, t) {
                            self.set_status(e, true);
                        }
                }
                Action::DragOut(id, slice) => {
                    let Some(j) = self.jobs.iter().find(|j| j.id == id) else { continue };
                    let Some(path) = j.path.clone() else { continue };
                    match slice {
                        None => self.pending_drag = Some(path),
                        Some((a, b)) => {
                            let dir = self.settings.output_dir.join("Slices");
                            match pipeline::export_slice(&self.tools, &path, a, b, j.slice_depth(), &dir) {
                                Ok(p) => self.pending_drag = Some(p),
                                Err(e) => self.set_status(tf(format!("Couldn't cut the slice: {e}"), format!("ตัดช่วงเสียงไม่ได้: {e}")), true),
                            }
                        }
                    }
                }
                Action::Remove(id) => {
                    if let Some(i) = self.jobs.iter().position(|j| j.id == id) {
                        let j = self.jobs.remove(i);
                        j.cancel.store(true, Ordering::Relaxed);
                        if self.player.current == Some(id) {
                            self.player.stop();
                        }
                        if let Some(p) = &j.path {
                            self.library.retain(|e| &e.path != p);
                            library::save(&self.library);
                        }
                    }
                }
                Action::Cancel(id) => {
                    if let Some(j) = self.jobs.iter_mut().find(|j| j.id == id) {
                        j.cancel.store(true, Ordering::Relaxed);
                        if j.stage == Stage::Queued {
                            j.stage = Stage::Canceled;
                        }
                    }
                }
                Action::Retry(id) => {
                    if let Some(j) = self.jobs.iter_mut().find(|j| j.id == id)
                        && j.opts.is_some() {
                            j.stage = Stage::Queued;
                            j.error = None;
                            j.progress = None;
                        }
                }
                Action::ScaleBpm(id, by) => {
                    let music = self.jobs.iter().find(|j| j.id == id).and_then(|j| j.music.clone());
                    if let Some(m) = music {
                        self.set_music(id, Music { bpm: m.bpm.map(|b| b * by), ..m });
                    }
                }
                Action::ShowInFolder(p) => util::show_in_folder(&p),
                Action::CopyPath(p) => {
                    ctx.copy_text(p.display().to_string());
                    self.set_status(t("Path copied", "คัดลอกที่อยู่ไฟล์แล้ว"), false);
                }
                Action::Open(u) => {
                    let _ = open::that(u);
                }
            }
        }
    }

    fn do_drag(&mut self, ctx: &egui::Context, path: PathBuf) {
        let Some(hwnd) = self.hwnd else {
            self.set_status(t("Dragging needs a native window", "หน้าต่างนี้ลากไฟล์ออกไม่ได้"), true);
            return;
        };
        let pos = ctx.input(|i| i.pointer.latest_pos()).unwrap_or(Pos2::ZERO);
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        match dragout::drag_file(hwnd, &path) {
            Ok(DragResult::Dropped) => self.set_status(tf(format!("Dropped \u{201c}{name}\u{201d}"), format!("วาง \u{201c}{name}\u{201d} แล้ว")), false),
            Ok(DragResult::Canceled) => {}
            Err(e) => self.set_status(tf(format!("Drag failed: {e}"), format!("ลากไฟล์ไม่สำเร็จ: {e}")), true),
        }
        // The mouse-up happened inside Windows' drag loop, so egui never saw it.
        self.inject_release = Some(pos);
        // Repaint requests made during the drag loop are lost; ask again from outside.
        let c = ctx.clone();
        thread::spawn(move || {
            for ms in [30, 150, 400] {
                thread::sleep(Duration::from_millis(ms));
                c.request_repaint();
                dragout::nudge_redraw(hwnd);
            }
        });
    }

    // ------------------------------------------------------------ UI pieces

    fn header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            logo(ui, &self.logo);
            ui.label(RichText::new("WaveGrab").family(bold()).size(22.0).color(TEXT));
            ui.label(RichText::new(t("YouTube & Spotify  →  WAV / MP3  →  drag into your DAW", "YouTube & Spotify  →  WAV / MP3  →  ลากเข้า DAW ได้ทันที")).color(MUTED));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = if self.show_settings { t("Close settings", "ปิดการตั้งค่า") } else { t("⚙  Settings", "⚙  ตั้งค่า") };
                if ui.button(label).clicked() {
                    self.show_settings = !self.show_settings;
                }
                ui.add_space(4.0);
                let before = self.settings.language;
                segmented(ui, &mut self.settings.language, &[(Lang::En, "EN"), (Lang::Th, "ไทย")]);
                if self.settings.language != before {
                    i18n::set(self.settings.language);
                }
            });
        });
        ui.add_space(10.0);

        // Link box.
        let ready = self.tools.ready();
        let box_focused = self.link_id.is_some_and(|id| ui.memory(|m| m.has_focus(id)));
        if box_focused && self.search_open() && !self.search.results.is_empty() {
            let n = self.search.results.len();
            let (down, up) = ui.input_mut(|i| {
                (i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown), i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp))
            });
            if down {
                self.search.highlight = (self.search.highlight + 1).min(n - 1);
            }
            if up {
                self.search.highlight = self.search.highlight.saturating_sub(1);
            }
        }
        if self.search_open() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.search.hidden = true;
        }
        ui.horizontal(|ui| {
            let te = egui::TextEdit::singleline(&mut self.input)
                .id_salt("link-input")
                .hint_text(t(
                    "Paste a YouTube or Spotify link (song, album, playlist), or type a song name",
                    "วางลิงก์ YouTube หรือ Spotify (เพลง อัลบั้ม เพลย์ลิสต์) หรือพิมพ์ชื่อเพลง",
                ))
                .font(FontId::proportional(15.0))
                .margin(Margin::symmetric(12, 9))
                .desired_width(ui.available_width() - 232.0);
            let r = ui.add(te);
            self.link_id = Some(r.id);
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            r.context_menu(|ui| {
                if ui.button(t("Paste", "วาง")).clicked() {
                    self.paste_link(false, false);
                    ui.close();
                }
                if ui.button(t("Paste and Grab", "วางแล้วดาวน์โหลดเลย")).clicked() {
                    self.paste_link(true, true);
                    ui.close();
                }
                ui.separator();
                if ui.add_enabled(!self.input.is_empty(), egui::Button::new(t("Copy", "คัดลอก"))).clicked() {
                    ui.ctx().copy_text(self.input.clone());
                    ui.close();
                }
                if ui.add_enabled(!self.input.is_empty(), egui::Button::new(t("Clear", "ล้าง"))).clicked() {
                    self.input.clear();
                    ui.close();
                }
            });
            if ui
                .add(egui::Button::new(RichText::new(t("📋  Paste", "📋  วาง")).size(14.0)).min_size(vec2(94.0, 38.0)))
                .on_hover_text(t(
                    "Replace the box with the link on the clipboard (Ctrl+V works too)",
                    "ใส่ลิงก์ที่คัดลอกไว้แทนข้อความในช่อง (กด Ctrl+V ก็ได้)",
                ))
                .clicked()
            {
                self.paste_link(true, false);
                r.request_focus();
            }
            let grab = ui.add_enabled(
                !self.input.trim().is_empty(),
                egui::Button::new(RichText::new(t("⬇  Grab", "⬇  ดาวน์โหลด")).family(bold()).size(15.0).color(Color32::BLACK))
                    .fill(ACCENT)
                    .min_size(vec2(118.0, 38.0)),
            );
            if grab.clicked() || enter {
                match self.search_pick_ready() {
                    Some(i) => self.pick(i),
                    None => self.submit(),
                }
                r.request_focus();
            }
        });
        if self.search_open() {
            self.search_list(ui);
        }
        ui.add_space(8.0);

        // Output format and quality.
        ui.horizontal(|ui| {
            ui.label(RichText::new(t("Format", "รูปแบบ")).color(MUTED));
            segmented(ui, &mut self.settings.format, &[(Format::Wav, "WAV"), (Format::Mp3, "MP3")]);
            ui.add_space(6.0);
            ui.label(RichText::new(t("Quality", "คุณภาพ")).color(MUTED));
            match self.settings.format {
                Format::Wav => {
                    egui::ComboBox::from_id_salt("wav-depth")
                        .selected_text(self.settings.wav_depth.label())
                        .width(180.0)
                        .show_ui(ui, |ui| {
                            for d in WavDepth::ALL {
                                ui.selectable_value(&mut self.settings.wav_depth, d, d.label());
                            }
                        });
                }
                Format::Mp3 => {
                    egui::ComboBox::from_id_salt("mp3-q")
                        .selected_text(self.settings.mp3_quality.label())
                        .width(180.0)
                        .show_ui(ui, |ui| {
                            for q in Mp3Quality::ALL {
                                ui.selectable_value(&mut self.settings.mp3_quality, q, q.label());
                            }
                        });
                }
            }
            egui::ComboBox::from_id_salt("rate")
                .selected_text(self.settings.sample_rate.label())
                .width(190.0)
                .show_ui(ui, |ui| {
                    for r in SampleRate::ALL {
                        ui.selectable_value(&mut self.settings.sample_rate, r, r.label());
                    }
                });
            ui.label(RichText::new("ⓘ").color(MUTED)).on_hover_text(quality_note());

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(t("Open", "เปิด")).on_hover_text(t("Open the download folder", "เปิดโฟลเดอร์ที่บันทึกไฟล์")).clicked() {
                    let _ = std::fs::create_dir_all(&self.settings.output_dir);
                    let _ = open::that(&self.settings.output_dir);
                }
                let shown = short_path(&self.settings.output_dir, 34);
                if ui
                    .button(format!("📁  {shown}"))
                    .on_hover_text(tf(
                        format!("Save to: {}\nClick to change", self.settings.output_dir.display()),
                        format!("บันทึกไปที่: {}\nคลิกเพื่อเปลี่ยน", self.settings.output_dir.display()),
                    ))
                    .clicked()
                    && let Some(d) = rfd::FileDialog::new().set_directory(&self.settings.output_dir).pick_folder() {
                        self.settings.output_dir = d;
                    }
            });
        });

        if self.settings.format == Format::Mp3 && self.tools.ffmpeg.is_some() && self.tools.mp3 == Mp3Encoder::MediaFoundation {
            ui.label(
                RichText::new(t(
                    "MP3s use Windows' built-in encoder. Install tools in Settings to get LAME, the better MP3 encoder (V0 needs it).",
                    "ตอนนี้ MP3 ใช้ตัวเข้ารหัสในตัวของ Windows ติดตั้งเครื่องมือในหน้าตั้งค่าเพื่อใช้ LAME ซึ่งให้คุณภาพ MP3 ดีกว่า (โหมด V0 ต้องใช้ LAME)",
                ))
                    .small()
                    .color(MUTED),
            );
        }

        // Tools.
        if let Some((msg, frac)) = self.tools_task.clone() {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(&msg);
                if let Some(f) = frac {
                    ui.add(egui::ProgressBar::new(f).desired_width(220.0).show_percentage());
                }
            });
        } else if !self.tools.detected {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new(t("Checking for yt-dlp and FFmpeg…", "กำลังตรวจหา yt-dlp และ FFmpeg…")).color(MUTED));
            });
        } else if !ready {
            ui.add_space(8.0);
            self.tools_banner(ui);
        }

        if self.show_settings {
            ui.add_space(8.0);
            self.settings_panel(ui);
        }
    }

    fn search_list(&mut self, ui: &mut egui::Ui) {
        let mut videos = self.search.videos;
        let mut hide = false;
        let mut picked = None;
        let tip = tf(
            format!("Click to download as {}", self.settings.output_options().describe()),
            format!("คลิกเพื่อดาวน์โหลดเป็น {}", self.settings.output_options().describe()),
        );
        self.request_thumbs();
        ui.add_space(6.0);
        egui::Frame::new()
            .fill(CARD)
            .stroke(Stroke::new(1.0, CARD_LINE))
            .corner_radius(10)
            .inner_margin(Margin::symmetric(8, 8))
            .show(ui, |ui| {
                let s = &self.search;
                ui.horizontal(|ui| {
                    segmented(ui, &mut videos, &[(false, t("Songs", "เพลง")), (true, t("Videos", "วิดีโอ"))]);
                    ui.add_space(4.0);
                    let about = if s.videos {
                        t("Music videos and other uploads", "มิวสิกวิดีโอและคลิปอื่น ๆ")
                    } else {
                        t("Songs on YouTube Music, with their artists", "เพลงใน YouTube Music พร้อมชื่อศิลปิน")
                    };
                    ui.label(RichText::new(about).small().color(MUTED));
                    if s.loading {
                        ui.spinner();
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_button(ui, "✕", t("Close the list (Esc)", "ปิดรายการ (Esc)")).clicked() {
                            hide = true;
                        }
                        if !s.results.is_empty() {
                            ui.label(RichText::new(t("↑ ↓ choose · Enter downloads", "↑ ↓ เลือก · Enter ดาวน์โหลด")).small().color(MUTED));
                        }
                    });
                });
                ui.add_space(2.0);
                if let Some(e) = &s.error {
                    ui.label(RichText::new(e).color(DANGER));
                } else if s.results.is_empty() {
                    let msg = if s.loading {
                        t("Searching…", "กำลังค้นหา…")
                    } else if s.videos {
                        t("Nothing found. Try adding the artist's name.", "ไม่พบ ลองพิมพ์ชื่อศิลปินเพิ่ม")
                    } else {
                        t("No songs found. Try the Videos tab, or add the artist's name.", "ไม่พบเพลง ลองดูแท็บวิดีโอ หรือพิมพ์ชื่อศิลปินเพิ่ม")
                    };
                    ui.label(RichText::new(msg).color(MUTED));
                }
                for (i, c) in s.results.iter().enumerate() {
                    let thumb = match c.list_thumb.as_ref().and_then(|u| self.thumbs.get(u)) {
                        Some(Thumb::Ready(tex)) => Some(tex),
                        _ => None,
                    };
                    if result_row(ui, c, thumb, i == s.highlight).on_hover_text(&tip).clicked() {
                        picked = Some(i);
                    }
                }
            });
        self.search.videos = videos;
        if hide {
            self.search.hidden = true;
        }
        if let Some(i) = picked {
            self.pick(i);
        }
    }

    fn tools_banner(&mut self, ui: &mut egui::Ui) {
        let t = &self.tools;
        let mut needed = Vec::new();
        if t.ytdlp.is_none() {
            needed.push("yt-dlp");
        }
        if t.ffmpeg.is_none() {
            needed.push("FFmpeg");
        }
        if t.js == tools::JsRuntime::None {
            needed.push("Deno");
        }
        let names = needed.join(" + ");
        let mut title = tf(
            format!("One-time setup: WaveGrab needs {names}"),
            format!("ตั้งค่าครั้งแรก: WaveGrab ต้องใช้ {names}"),
        );
        if t.ffmpeg.is_some() && t.mp3 != Mp3Encoder::Lame {
            title.push_str(i18n::t(
                " (and will add an FFmpeg with the LAME MP3 encoder)",
                " (และจะติดตั้ง FFmpeg ที่มีตัวเข้ารหัส MP3 แบบ LAME ให้ด้วย)",
            ));
        }
        egui::Frame::new()
            .fill(Color32::from_rgb(44, 36, 24))
            .stroke(Stroke::new(1.0, ACCENT.gamma_multiply(0.5)))
            .corner_radius(10)
            .inner_margin(Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                // A plain row: the text column, then the button. (A right-to-left layout here
                // would take the whole height that's left in the header.)
                ui.horizontal(|ui| {
                    let button_w = 140.0;
                    let text_w = (ui.available_width() - button_w - 12.0).max(200.0);
                    ui.vertical(|ui| {
                        ui.set_width(text_w);
                        ui.add(egui::Label::new(RichText::new(title).family(bold())).wrap());
                        ui.add(
                            egui::Label::new(
                                RichText::new(i18n::t(
                                    "yt-dlp fetches the audio, FFmpeg converts it, and a JavaScript runtime lets \
                                     yt-dlp read YouTube (your Node 22+ counts; otherwise Deno is added). Everything \
                                     comes from the projects' official GitHub releases and goes into WaveGrab's \
                                     tools folder.",
                                    "yt-dlp ใช้ดึงเสียง FFmpeg ใช้แปลงไฟล์ และต้องมีตัวรัน JavaScript เพื่อให้ yt-dlp \
                                     อ่าน YouTube ได้ (ถ้ามี Node 22 ขึ้นไปก็ใช้ได้เลย ไม่อย่างนั้นจะติดตั้ง Deno ให้) \
                                     ทั้งหมดดาวน์โหลดจาก GitHub ทางการของแต่ละโปรเจกต์ และเก็บไว้ในโฟลเดอร์ tools ของ WaveGrab",
                                ))
                                .color(MUTED),
                            )
                            .wrap(),
                        );
                    });
                    ui.add_space(12.0);
                    let button = egui::Button::new(RichText::new(i18n::t("Install tools", "ติดตั้งเครื่องมือ")).family(bold()).color(Color32::BLACK))
                        .fill(ACCENT)
                        .min_size(vec2(button_w - 12.0, 32.0));
                    if ui.add(button).clicked() {
                        self.install_tools();
                    }
                });
            });
    }

    fn settings_panel(&mut self, ui: &mut egui::Ui) {
        egui::Frame::new()
            .fill(CARD)
            .corner_radius(10)
            .inner_margin(Margin::symmetric(14, 12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::Grid::new("settings-grid").num_columns(2).spacing(vec2(18.0, 10.0)).show(ui, |ui| {
                    ui.label(RichText::new(t("Downloads at once", "ดาวน์โหลดพร้อมกัน")).color(MUTED));
                    ui.add(egui::Slider::new(&mut self.settings.parallel, 1..=4));
                    ui.end_row();

                    ui.label(RichText::new(t("Use browser sign-in", "ใช้บัญชีจากเบราว์เซอร์")).color(MUTED));
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("cookies")
                            .selected_text(self.settings.cookies.label())
                            .show_ui(ui, |ui| {
                                for b in CookieBrowser::ALL {
                                    ui.selectable_value(&mut self.settings.cookies, b, b.label());
                                }
                            });
                        ui.add(egui::Label::new(
                            RichText::new(t(
                                "Lets yt-dlp use your YouTube login (age-restricted videos; Premium can get \
                                 256 kbps on YouTube Music). Firefox works best; Chrome may need to be closed.",
                                "ให้ yt-dlp ใช้บัญชี YouTube ของคุณ (วิดีโอจำกัดอายุ และ Premium ได้เสียง 256 kbps \
                                 บน YouTube Music) ใช้ Firefox ดีที่สุด ส่วน Chrome อาจต้องปิดเบราว์เซอร์ก่อน",
                            ))
                            .small()
                            .color(MUTED),
                        ).wrap());
                    });
                    ui.end_row();

                    ui.label(RichText::new(t("MP3 cover art", "ปกเพลงใน MP3")).color(MUTED));
                    ui.checkbox(
                        &mut self.settings.embed_cover,
                        t("Embed album art / thumbnail in MP3 files", "ใส่ภาพปกอัลบั้ม / ภาพตัวอย่างในไฟล์ MP3"),
                    );
                    ui.end_row();

                    ui.label(RichText::new(t("yt-dlp updates", "อัปเดต yt-dlp")).color(MUTED));
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.settings.auto_update_ytdlp, t("Check every few days", "ตรวจหาอัปเดตทุก 3 วัน"));
                        if ui.add_enabled(self.tools.ytdlp.is_some() && self.tools_task.is_none(), egui::Button::new(t("Update now", "อัปเดตตอนนี้"))).clicked() {
                            self.update_ytdlp();
                        }
                    });
                    ui.end_row();

                    ui.label(RichText::new(t("Tools", "เครื่องมือ")).color(MUTED));
                    ui.horizontal(|ui| {
                        ui.label(self.tools.summary());
                        let missing = self.tools.missing();
                        if !missing.is_empty()
                            && ui
                                .add_enabled(self.tools_task.is_none(), egui::Button::new(t("Install missing", "ติดตั้งส่วนที่ขาด")))
                                .on_hover_text({
                                    let names = missing.iter().map(|m| m.label()).collect::<Vec<_>>().join(", ");
                                    let dir = tools::tools_dir().display().to_string();
                                    tf(format!("Downloads {names} into {dir}"), format!("ดาวน์โหลด {names} ไปไว้ที่ {dir}"))
                                })
                                .clicked()
                        {
                            self.install_tools();
                        }
                        if ui.button(t("Tools folder", "โฟลเดอร์เครื่องมือ")).clicked() {
                            let _ = std::fs::create_dir_all(tools::tools_dir());
                            let _ = open::that(tools::tools_dir());
                        }
                    });
                    ui.end_row();
                });
            });
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(self.tools.summary()).small().color(MUTED));
            ui.separator();

            // Preview volume. Only affects listening in WaveGrab, never the files.
            let v = self.settings.preview_volume;
            ui.add_sized(
                [34.0, 18.0],
                egui::Label::new(RichText::new(format!("{:.0}%", v * 100.0)).small().color(MUTED)),
            );
            ui.spacing_mut().slider_width = 120.0;
            let slider = ui
                .add(egui::Slider::new(&mut self.settings.preview_volume, 0.0..=1.0).show_value(false))
                .on_hover_text(t(
                    "Preview volume (doesn't change the downloaded files)",
                    "ระดับเสียงตอนฟังตัวอย่าง (ไม่มีผลกับไฟล์ที่ดาวน์โหลด)",
                ));
            if slider.changed() {
                self.unmute_volume = None;
                self.player.set_volume(self.settings.preview_volume);
            }
            if slider.hovered() {
                let scroll = ui.input(|i| i.smooth_scroll_delta.y);
                if scroll != 0.0 {
                    self.settings.preview_volume = (self.settings.preview_volume + scroll / 1000.0).clamp(0.0, 1.0);
                    self.player.set_volume(self.settings.preview_volume);
                }
            }
            let icon = if v <= 0.0 { "🔇" } else if v < 0.5 { "🔈" } else { "🔊" };
            let tip = if v <= 0.0 { t("Unmute preview", "เปิดเสียงตัวอย่าง") } else { t("Mute preview", "ปิดเสียงตัวอย่าง") };
            if icon_button(ui, icon, tip).clicked() {
                if v > 0.0 {
                    self.unmute_volume = Some(v);
                    self.settings.preview_volume = 0.0;
                } else {
                    self.settings.preview_volume = self.unmute_volume.take().unwrap_or(0.5);
                }
                self.player.set_volume(self.settings.preview_volume);
            }

            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                if let Some((text, err, at)) = &self.status
                    && (at.elapsed() < Duration::from_secs(8) || *err)
                {
                    let color = if *err { DANGER } else { GOOD };
                    let r = ui.add(egui::Label::new(RichText::new(text).color(color)).truncate());
                    if *err && r.clicked() {
                        self.status = None;
                    }
                }
            });
        });
    }

    fn track_list(&mut self, ui: &mut egui::Ui) {
        let mut actions = Vec::new();
        let now_playing = self.player.current;
        let pos = self.player.position();
        let paused = self.player.is_paused();
        let ready = self.tools.ready();

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(4.0);
            for (_, label) in &self.resolving {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(tf(format!("Reading {label}…"), format!("กำลังอ่าน {label}…"))).color(MUTED));
                });
                ui.add_space(6.0);
            }
            if self.jobs.is_empty() && self.resolving.is_empty() {
                empty_state(ui);
            }
            for job in &mut self.jobs {
                let playing = (now_playing == Some(job.id)).then_some(pos).flatten();
                card(ui, job, playing, paused, ready, &mut actions);
                ui.add_space(10.0);
            }
        });
        let ctx = ui.ctx().clone();
        self.apply(&ctx, actions);
    }

    fn keys(&mut self, ctx: &egui::Context) {
        let typing = ctx.memory(|m| m.focused().is_some());
        if !typing && ctx.input(|i| i.key_pressed(egui::Key::Space)) && self.player.current.is_some() {
            self.player.toggle_pause();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            for j in &mut self.jobs {
                j.selection = None;
            }
        }
    }
}

fn quality_note() -> &'static str {
    t(QUALITY_NOTE_EN, QUALITY_NOTE_TH)
}

const QUALITY_NOTE_TH: &str = "WaveGrab ดาวน์โหลดเสียงคุณภาพดีที่สุดที่ YouTube มีเสมอ \
(ปกติเป็น Opus ประมาณ 130–160 kbps ที่ 48 kHz) และแปลงไฟล์เพียงครั้งเดียว\n\n\
• WAV 32-bit float คือสำเนาที่ตรงกับเสียงที่ถอดรหัสออกมาทุกประการ คุณภาพสูงสุด \
และ DAW ทุกตัวเปิดได้โดยตรง ส่วน 24-bit ใช้งานจริงแทบไม่ต่างกัน\n\
• MP3 320 kbps เข้ารหัสครั้งเดียวจากไฟล์ต้นฉบับ\n\n\
ตั้งค่าสูงขึ้นจะเก็บทุกอย่างที่ต้นฉบับมีไว้ครบ แต่เพิ่มรายละเอียดที่ต้นฉบับไม่มีไม่ได้ \
เพลงจาก Spotify จะหาเพลงเดียวกันบน YouTube Music มาแทน เพราะเสียงของ Spotify มีการป้องกัน DRM";

const QUALITY_NOTE_EN: &str = "WaveGrab always downloads the best audio stream YouTube has \
(usually Opus around 130–160 kbps at 48 kHz) and converts it exactly once.\n\n\
• WAV 32-bit float is a perfect copy of the decoded audio — the highest quality, and \
every DAW reads it natively. 24-bit is equivalent for all practical purposes.\n\
• MP3 320 kbps is a single encode from the original stream.\n\n\
Higher settings keep everything the source has, but can't add detail that isn't in it. \
Spotify tracks are matched to the same song on YouTube Music, because Spotify's own \
streams are DRM-protected.";

impl eframe::App for WaveGrabApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.hwnd = hwnd_of(frame);
        if !self.icons_set
            && let Some(h) = self.hwnd
        {
            // The exe's own icon, at the right size for every place Windows shows it.
            dragout::set_window_icons(h);
            self.icons_set = true;
        }
        i18n::set(self.settings.language);
        self.drain();
        self.update_search();
        self.schedule();
        self.player.poll();
        let ctx = ui.ctx().clone();
        self.keys(&ctx);

        egui::Panel::top("header")
            .frame(egui::Frame::new().fill(PANEL).inner_margin(Margin { left: 18, right: 18, top: 14, bottom: 12 }))
            .show(ui, |ui| self.header(ui));
        egui::Panel::bottom("status")
            .frame(egui::Frame::new().fill(PANEL).inner_margin(Margin::symmetric(18, 6)))
            .show(ui, |ui| self.status_bar(ui));
        egui::CentralPanel::no_frame()
            .frame(egui::Frame::new().fill(BG).inner_margin(Margin { left: 18, right: 12, top: 12, bottom: 0 }))
            .show(ui, |ui| self.track_list(ui));

        if self.settings != self.saved_settings {
            self.settings.save();
            self.saved_settings = self.settings.clone();
        }
        if let Some(path) = self.pending_drag.take() {
            self.do_drag(&ctx, path);
        }
        if self.player.current.is_some() && !self.player.is_paused() {
            ctx.request_repaint_after(Duration::from_millis(33));
        }
    }

    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if let Some(pos) = self.inject_release.take() {
            raw_input.events.push(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            });
            raw_input.events.push(egui::Event::PointerGone);
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        for j in &self.jobs {
            j.cancel.store(true, Ordering::Relaxed);
        }
        // Give running yt-dlp/FFmpeg processes a moment to be stopped.
        if self.jobs.iter().any(|j| j.stage.is_active()) {
            thread::sleep(Duration::from_millis(400));
        }
    }
}

fn hwnd_of(frame: &eframe::Frame) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match frame.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }
}

// ---------------------------------------------------------------- widgets

/// The same picture as the exe icon (scripts/make_icon.py), so the two always match.
fn logo(ui: &mut egui::Ui, tex: &egui::TextureHandle) {
    ui.add(egui::Image::from_texture(egui::load::SizedTexture::from_handle(tex)).fit_to_exact_size(vec2(30.0, 30.0)));
}

fn segmented<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, options: &[(T, &str)]) {
    egui::Frame::new()
        .fill(Color32::from_rgb(30, 34, 42))
        .corner_radius(8)
        .inner_margin(Margin::same(2))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            // Inside a right-to-left row, add the options backwards so they still read left to right.
            let rtl = ui.layout().main_dir() == egui::Direction::RightToLeft;
            let ordered: Vec<&(T, &str)> = if rtl { options.iter().rev().collect() } else { options.iter().collect() };
            ui.horizontal(|ui| {
                for (v, label) in ordered {
                    let on = *value == *v;
                    let text = RichText::new(*label).family(bold()).color(if on { Color32::BLACK } else { MUTED });
                    let b = egui::Button::new(text)
                        .fill(if on { ACCENT } else { Color32::TRANSPARENT })
                        .stroke(Stroke::NONE)
                        .min_size(vec2(52.0, 24.0));
                    if ui.add(b).clicked() {
                        *value = *v;
                    }
                }
            });
        });
}

fn empty_state(ui: &mut egui::Ui) {
    ui.add_space(50.0);
    ui.vertical_centered(|ui| {
        ui.label(RichText::new(t("Paste a link to get started", "วางลิงก์เพื่อเริ่มต้น")).family(bold()).size(20.0).color(TEXT));
        ui.add_space(8.0);
        for line in [
            t("YouTube & YouTube Music: videos, playlists, albums", "YouTube และ YouTube Music: วิดีโอ เพลย์ลิสต์ อัลบั้ม"),
            t(
                "Spotify: tracks, albums and playlists (up to 100 songs), matched on YouTube Music",
                "Spotify: เพลง อัลบั้ม และเพลย์ลิสต์ (สูงสุด 100 เพลง) โดยหาเพลงเดียวกันบน YouTube Music",
            ),
            t("Or type a song name and pick the right artist from the list", "หรือพิมพ์ชื่อเพลง แล้วเลือกศิลปินที่ใช่จากรายการ"),
        ] {
            ui.label(RichText::new(line).color(MUTED));
        }
        ui.add_space(14.0);
        ui.label(
            RichText::new(t(
                "When a track is done, drag its waveform straight into your DAW.",
                "โหลดเสร็จแล้ว ลากเวฟฟอร์มเข้า DAW ได้เลย",
            ))
                .color(ACCENT),
        );
        ui.label(
            RichText::new(t(
                "Click to play from any spot · ✂ Slice (or Shift-drag) selects a part, then drag the slice out",
                "คลิกเพื่อเล่นจากจุดไหนก็ได้ · ✂ ตัดช่วง (หรือ Shift+ลาก) เพื่อเลือกบางส่วน แล้วลากช่วงนั้นออกไป",
            ))
            .color(MUTED),
        );
    });
}

/// One search result: cover, then title on top and artist (and album) below, length on the right.
fn result_row(ui: &mut egui::Ui, c: &Candidate, thumb: Option<&egui::TextureHandle>, highlighted: bool) -> egui::Response {
    use egui::text::{LayoutJob, TextWrapping};
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 50.0), Sense::click());
    let hot = resp.hovered() || highlighted;
    let painter = ui.painter();
    if hot {
        painter.rect_filled(rect, 6, Color32::from_rgb(40, 46, 56));
    }
    if highlighted {
        painter.rect_filled(Rect::from_min_size(rect.min + vec2(0.0, 10.0), vec2(3.0, rect.height() - 20.0)), 2, ACCENT);
    }

    // Album covers are square; video frames are 16:9.
    let slot_size = if c.is_song { vec2(40.0, 40.0) } else { vec2(64.0, 36.0) };
    let slot = Rect::from_min_size(pos2(rect.left() + 10.0, rect.center().y - slot_size.y / 2.0), slot_size);
    match thumb {
        Some(tex) => {
            egui::Image::from_texture(egui::load::SizedTexture::from_handle(tex))
                .uv(cover_uv(tex.resolution_vec2(), slot_size))
                .corner_radius(5)
                .paint_at(ui, slot);
        }
        None => {
            painter.rect_filled(slot, 5, Color32::from_rgb(36, 41, 50));
            painter.text(slot.center(), Align2::CENTER_CENTER, "♪", FontId::proportional(16.0), MUTED);
        }
    }
    let rect = Rect::from_min_max(pos2(slot.right() - 2.0, rect.top() + 3.0), rect.max);

    let right = if hot { 150.0 } else { 70.0 };
    let width = (rect.width() - 14.0 - right).max(40.0);
    let line = |job: &mut LayoutJob| job.wrap = TextWrapping::truncate_at_width(width);

    let names = c.names();
    let mut title = LayoutJob::single_section(names.title, egui::TextFormat::simple(FontId::new(14.5, bold()), TEXT));
    line(&mut title);
    painter.galley(rect.min + vec2(12.0, 4.0), painter.layout_job(title), TEXT);

    let small = FontId::proportional(13.0);
    let mut sub = LayoutJob::default();
    let artist = if names.artist.is_empty() { "—" } else { names.artist.as_str() };
    sub.append(artist, 0.0, egui::TextFormat::simple(small.clone(), ACCENT.gamma_multiply(0.9)));
    let extra = match (names.album.filter(|a| !a.is_empty()), names.uploader) {
        (Some(a), _) => Some(a),
        (None, Some(u)) => Some(tf(format!("uploaded by {u}"), format!("อัปโหลดโดย {u}"))),
        _ => None,
    };
    if let Some(x) = extra {
        sub.append(&format!("  ·  {x}"), 0.0, egui::TextFormat::simple(small, MUTED));
    }
    line(&mut sub);
    painter.galley(rect.min + vec2(12.0, 24.0), painter.layout_job(sub), TEXT);

    let mut x = rect.right() - 10.0;
    if hot {
        let label = painter.layout_no_wrap(t("⬇  Grab", "⬇  ดาวน์โหลด").to_string(), FontId::new(13.0, bold()), Color32::BLACK);
        let pill = Rect::from_min_size(pos2(x - label.size().x - 20.0, rect.center().y - 12.0), vec2(label.size().x + 20.0, 24.0));
        painter.rect_filled(pill, 6, ACCENT);
        painter.galley(pill.center() - label.size() / 2.0, label, Color32::BLACK);
        x = pill.left() - 10.0;
    }
    if let Some(d) = c.duration {
        painter.text(pos2(x, rect.center().y), Align2::RIGHT_CENTER, util::fmt_time(d), FontId::proportional(13.0), MUTED);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The part of a picture that fills `slot` without stretching (cropped from the middle).
fn cover_uv(tex: egui::Vec2, slot: egui::Vec2) -> Rect {
    let (ta, sa) = (tex.x / tex.y.max(1.0), slot.x / slot.y);
    if ta > sa {
        let w = sa / ta;
        Rect::from_min_max(pos2((1.0 - w) / 2.0, 0.0), pos2((1.0 + w) / 2.0, 1.0))
    } else {
        let h = ta / sa;
        Rect::from_min_max(pos2(0.0, (1.0 - h) / 2.0), pos2(1.0, (1.0 + h) / 2.0))
    }
}

/// Download a list picture and shrink it so its short side is 96 px (sharp at 200% scaling).
fn fetch_thumb(url: &str) -> Option<egui::ColorImage> {
    let bytes = util::http().get(url).call().ok()?.into_body().with_config().limit(4 * 1024 * 1024).read_to_vec().ok()?;
    let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    let k = 96.0 / w.min(h).max(1) as f32;
    let img = if k < 1.0 {
        let (nw, nh) = (((w as f32 * k).round() as u32).max(1), ((h as f32 * k).round() as u32).max(1));
        image::imageops::resize(&img, nw, nh, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let size = [img.width() as usize, img.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()))
}

fn chip(ui: &mut egui::Ui, text: &str, fg: Color32, bg: Color32) -> egui::Response {
    egui::Frame::new()
        .fill(bg)
        .corner_radius(5)
        .inner_margin(Margin::symmetric(6, 1))
        .show(ui, |ui| {
            ui.add(egui::Label::new(RichText::new(text).small().color(fg)).selectable(false));
        })
        .response
}

/// Tempo and key, next to a finished track's format.
fn music_chips(ui: &mut egui::Ui, m: &Music) {
    if let Some(bpm) = m.bpm_text() {
        chip(ui, &bpm, TEXT, CARD_LINE).on_hover_text(t(
            "Estimated tempo. If it sounds wrong, right-click the waveform\nto pick half, double or another likely tempo.",
            "เทมโปโดยประมาณ ถ้าไม่ตรง คลิกขวาที่เวฟฟอร์ม\nเพื่อเลือกครึ่งหนึ่ง สองเท่า หรือค่าอื่นที่เป็นไปได้",
        ));
    }
    if let Some(key) = m.key_text() {
        let camelot = m.camelot.as_deref().unwrap_or("–");
        let sure = m.key_confidence * 100.0;
        chip(ui, &key, if m.key_is_sure() { TEXT } else { MUTED }, CARD_LINE).on_hover_text(tf(
            format!("Estimated key · Camelot {camelot} · about {sure:.0}% sure"),
            format!("คีย์โดยประมาณ · Camelot {camelot} · มั่นใจราว {sure:.0}%"),
        ));
    }
}

fn icon_button(ui: &mut egui::Ui, text: &str, tip: &str) -> egui::Response {
    ui.add(egui::Button::new(RichText::new(text).size(14.0)).frame(false).min_size(vec2(28.0, 28.0)))
        .on_hover_text(tip)
}

fn card(
    ui: &mut egui::Ui,
    job: &mut Job,
    playing_pos: Option<f64>,
    paused: bool,
    tools_ready: bool,
    actions: &mut Vec<Action>,
) {
    let is_playing = playing_pos.is_some() && !paused;
    egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, if playing_pos.is_some() { ACCENT.gamma_multiply(0.45) } else { CARD_LINE }))
        .corner_radius(12)
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                // Left: play button or stage indicator.
                if job.stage == Stage::Done && job.path.is_some() {
                    if play_button(ui, is_playing).clicked() {
                        actions.push(Action::TogglePlay(job.id));
                    }
                } else if job.stage.is_active() {
                    ui.add_sized([36.0, 36.0], egui::Spinner::new().size(18.0).color(ACCENT));
                } else {
                    let (t, c) = match job.stage {
                        Stage::Failed => ("!", DANGER),
                        Stage::Canceled => ("–", MUTED),
                        _ => ("…", MUTED),
                    };
                    ui.add_sized([36.0, 36.0], egui::Label::new(RichText::new(t).size(18.0).color(c)));
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    // Right: actions.
                    let tip = if job.stage.is_active() {
                        t("Stop and remove", "หยุดและนำออก")
                    } else {
                        t("Remove from list (the file stays)", "นำออกจากรายการ (ไฟล์ยังอยู่)")
                    };
                    if icon_button(ui, "✕", tip).clicked() {
                        actions.push(Action::Remove(job.id));
                    }
                    if (job.stage.is_active() || job.stage == Stage::Queued)
                        && ui.small_button(t("Cancel", "ยกเลิก")).clicked() {
                            actions.push(Action::Cancel(job.id));
                        }
                    if matches!(job.stage, Stage::Failed | Stage::Canceled) && job.opts.is_some()
                        && ui.small_button(t("Retry", "ลองใหม่")).clicked() {
                            actions.push(Action::Retry(job.id));
                        }
                    if let Some(p) = &job.path
                        && icon_button(ui, "📂", t("Show in folder", "แสดงในโฟลเดอร์")).clicked() {
                            actions.push(Action::ShowInFolder(p.clone()));
                        }
                    if job.stage == Stage::Done && job.peaks.is_some() {
                        let on = job.slice_mode;
                        let b = egui::Button::new(RichText::new(t("✂ Slice", "✂ ตัดช่วง")).size(13.0).color(if on { Color32::BLACK } else { MUTED }))
                            .fill(if on { ACCENT } else { Color32::TRANSPARENT })
                            .min_size(vec2(0.0, 26.0));
                        if ui
                            .add(b)
                            .on_hover_text(t(
                                "Slice mode: drag across the waveform to select a part, then drag the selection into your DAW.\nShift-drag selects in any mode.",
                                "โหมดตัดช่วง: ลากบนเวฟฟอร์มเพื่อเลือกบางส่วน แล้วลากช่วงที่เลือกเข้า DAW\nกด Shift ค้างแล้วลากเพื่อเลือกได้ทุกโหมด",
                            ))
                            .clicked()
                        {
                            job.slice_mode = !job.slice_mode;
                            if !job.slice_mode {
                                job.selection = None;
                            }
                        }
                    }

                    // Middle: title and details, truncated to the space left.
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        ui.add(egui::Label::new(RichText::new(&job.title).family(bold()).size(15.0).color(TEXT)).truncate());
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if !job.artist.is_empty() {
                                // A long list of artists shouldn't push the chips off the card.
                                ui.scope(|ui| {
                                    ui.set_max_width((ui.available_width() - 330.0).max(80.0));
                                    ui.add(egui::Label::new(RichText::new(&job.artist).color(MUTED)).truncate());
                                });
                            }
                            chip(ui, &job.format_desc, ACCENT, ACCENT.gamma_multiply(0.14));
                            if job.item.is_spotify() {
                                chip(ui, "Spotify", SPOTIFY, SPOTIFY.gamma_multiply(0.14));
                            }
                            if let Some(m) = &job.music {
                                music_chips(ui, m);
                            }
                        });
                    });
                });
            });

            ui.add_space(6.0);
            match job.stage {
                Stage::Done => waveform_widget(ui, job, playing_pos, actions),
                Stage::Failed => {
                    ui.add(
                        egui::Label::new(RichText::new(job.error.as_deref().unwrap_or(t("Failed", "ไม่สำเร็จ"))).color(DANGER).small())
                            .wrap()
                            .selectable(true),
                    );
                }
                Stage::Canceled => {
                    ui.label(RichText::new(t("Canceled", "ยกเลิกแล้ว")).color(MUTED));
                }
                Stage::Queued => {
                    let text = if tools_ready {
                        t("Waiting for a free slot…", "รอคิวดาวน์โหลด…")
                    } else {
                        t("Waiting for tools — see the setup box above", "รอเครื่องมือ — ดูกล่องตั้งค่าด้านบน")
                    };
                    ui.label(RichText::new(text).color(MUTED));
                }
                s => {
                    let label = match job.progress {
                        Some(p) => format!("{} · {:.0}%", s.label(), p * 100.0),
                        None => format!("{}…", s.label()),
                    };
                    ui.add(
                        egui::ProgressBar::new(job.progress.unwrap_or(0.0))
                            .text(RichText::new(label).small())
                            .fill(ACCENT.gamma_multiply(0.8))
                            .animate(job.progress.is_none())
                            .desired_height(20.0),
                    );
                }
            }

            if let Some(m) = &job.matched {
                ui.add_space(2.0);
                let (prefix, color) = if job.low_confidence {
                    (t("⚠ Check this match — YouTube Music: ", "⚠ ตรวจดูว่าเพลงตรงไหม — YouTube Music: "), WARN)
                } else {
                    (t("Matched on YouTube Music: ", "เจอใน YouTube Music: "), MUTED)
                };
                ui.add(egui::Label::new(RichText::new(format!("{prefix}{m}")).small().color(color)).truncate());
            }
        });
}

fn play_button(ui: &mut egui::Ui, playing: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
    let hovered = resp.hovered();
    let p = ui.painter();
    p.circle_filled(rect.center(), 17.0, if hovered { ACCENT } else { ACCENT.gamma_multiply(0.9) });
    let c = rect.center();
    let ink = Color32::from_rgb(25, 18, 8);
    if playing {
        p.rect_filled(Rect::from_center_size(c - vec2(4.0, 0.0), vec2(4.0, 13.0)), 1, ink);
        p.rect_filled(Rect::from_center_size(c + vec2(4.0, 0.0), vec2(4.0, 13.0)), 1, ink);
    } else {
        let pts = vec![c + vec2(-4.0, -7.5), c + vec2(-4.0, 7.5), c + vec2(8.0, 0.0)];
        p.add(egui::Shape::convex_polygon(pts, ink, Stroke::NONE));
    }
    resp.on_hover_text(if playing { t("Pause (Space)", "หยุดชั่วคราว (Space)") } else { t("Play", "เล่น") })
}

fn waveform_widget(ui: &mut egui::Ui, job: &mut Job, playing_pos: Option<f64>, actions: &mut Vec<Action>) {
    let height = 88.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 8, WAVE_BG);

    let Some(peaks) = job.peaks.clone() else {
        let text = match &job.peaks_error {
            Some(e) => tf(format!("Couldn't draw the waveform: {e}"), format!("วาดเวฟฟอร์มไม่ได้: {e}")),
            None => t("Drawing waveform…", "กำลังวาดเวฟฟอร์ม…").into(),
        };
        painter.text(rect.center(), Align2::CENTER_CENTER, text, FontId::proportional(13.0), MUTED);
        if resp.drag_started() {
            actions.push(Action::DragOut(job.id, None));
        }
        return;
    };

    let inner = rect.shrink2(vec2(8.0, 6.0));
    let dur = peaks.duration.max(0.001);
    let x_to_t = |x: f32| ((x - inner.left()) / inner.width()).clamp(0.0, 1.0) as f64 * dur;
    let t_to_x = |t: f64| inner.left() + (t / dur).clamp(0.0, 1.0) as f32 * inner.width();

    // Interaction first, so this frame already draws the result.
    let shift = ui.input(|i| i.modifiers.shift);
    let selecting = shift || job.slice_mode;
    if resp.drag_started() {
        let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(rect.center());
        let t0 = x_to_t(origin.x);
        let slice = job.selection.filter(|(a, b)| t0 >= *a && t0 <= *b && b - a > 0.02);
        if !shift && slice.is_some() {
            actions.push(Action::DragOut(job.id, slice));
        } else if selecting {
            job.sel_anchor = Some(t0);
            job.selection = Some((t0, t0));
        } else {
            actions.push(Action::DragOut(job.id, None));
        }
    }
    if let Some(anchor) = job.sel_anchor {
        if let Some(p) = resp.interact_pointer_pos() {
            let t = x_to_t(p.x);
            job.selection = Some((anchor.min(t), anchor.max(t)));
        }
        if resp.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
            job.sel_anchor = None;
            if job.selection.is_some_and(|(a, b)| b - a < 0.02) {
                job.selection = None;
            }
        }
    }
    if resp.double_clicked() {
        job.selection = None;
    } else if resp.clicked()
        && let Some(p) = resp.interact_pointer_pos() {
            actions.push(Action::PlayFrom(job.id, x_to_t(p.x)));
        }

    // Peaks, one column per physical pixel, as a single mesh.
    let ppp = ui.ctx().pixels_per_point();
    let cols = ((inner.width() * ppp).round() as usize).max(1);
    if job.wave_cache.as_ref().map(|c| c.0) != Some(cols) {
        job.wave_cache = Some((cols, peaks.columns(cols)));
    }
    let data = &job.wave_cache.as_ref().unwrap().1;
    let col_w = inner.width() / cols as f32;
    let mid = inner.center().y;
    let half = inner.height() / 2.0;
    let played_x = playing_pos.map(t_to_x);
    let mut mesh = egui::Mesh::default();
    for (i, (mn, mx, rms)) in data.iter().enumerate() {
        let x0 = inner.left() + i as f32 * col_w;
        let x1 = x0 + col_w;
        let played = played_x.is_some_and(|px| x0 < px);
        let base = if played { WAVE_PLAYED } else { WAVE };
        let top = mid - mx.clamp(-1.0, 1.0) * half;
        let bot = (mid - mn.clamp(-1.0, 1.0) * half).max(top + 1.0 / ppp);
        mesh.add_colored_rect(Rect::from_min_max(pos2(x0, top), pos2(x1, bot)), base.gamma_multiply(0.55));
        let r = rms.min(1.0) * half;
        if r > 0.3 / ppp {
            mesh.add_colored_rect(Rect::from_min_max(pos2(x0, mid - r), pos2(x1, mid + r)), base);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
    painter.line_segment([pos2(inner.left(), mid), pos2(inner.right(), mid)], Stroke::new(1.0, Color32::from_white_alpha(14)));

    // Selection.
    let hover = resp.hover_pos();
    if let Some((a, b)) = job.selection {
        let sel = Rect::from_min_max(pos2(t_to_x(a), rect.top()), pos2(t_to_x(b), rect.bottom()));
        painter.rect_filled(sel, 0, ACCENT.gamma_multiply(0.16));
        painter.line_segment([sel.left_top(), sel.left_bottom()], Stroke::new(1.5, ACCENT));
        painter.line_segment([sel.right_top(), sel.right_bottom()], Stroke::new(1.5, ACCENT));
    }
    // Playhead.
    if let Some(px) = played_x {
        painter.line_segment([pos2(px, rect.top()), pos2(px, rect.bottom())], Stroke::new(1.5, Color32::WHITE));
    }
    // Hover line and hint.
    if let Some(h) = hover {
        painter.line_segment([pos2(h.x, rect.top()), pos2(h.x, rect.bottom())], Stroke::new(1.0, Color32::from_white_alpha(70)));
        let ht = x_to_t(h.x);
        let over_sel = job.selection.is_some_and(|(a, b)| ht >= a && ht <= b && b - a > 0.02);
        let hint = if job.sel_anchor.is_some() {
            t("Release to set the slice", "ปล่อยเมาส์เพื่อกำหนดช่วง")
        } else if over_sel && !shift {
            t("↗  Drag the selection into your DAW", "↗  ลากช่วงที่เลือกเข้า DAW")
        } else if selecting {
            t("Drag to select a slice", "ลากเพื่อเลือกช่วง")
        } else {
            t("↗  Drag into your DAW", "↗  ลากเข้า DAW")
        };
        pill(&painter, pos2(rect.right() - 8.0, rect.top() + 6.0), Align2::RIGHT_TOP, &hint);
        pill(&painter, pos2(h.x + 6.0, rect.bottom() - 6.0), Align2::LEFT_BOTTOM, &util::fmt_time(ht));
    }
    painter.rect_stroke(rect, 8, Stroke::new(1.0, CARD_LINE), StrokeKind::Inside);

    let hover_t = hover.map(|h| x_to_t(h.x));
    let over_sel = hover_t.is_some_and(|t| job.selection.is_some_and(|(a, b)| t >= a && t <= b && b - a > 0.02));
    let cursor = if job.sel_anchor.is_some() || (selecting && (shift || !over_sel)) {
        egui::CursorIcon::Text
    } else {
        egui::CursorIcon::Grab
    };
    let resp = resp.on_hover_cursor(cursor);
    let path = job.path.clone();
    resp.context_menu(|ui| {
        if let Some(p) = &path {
            if ui.button(t("Show in folder", "แสดงในโฟลเดอร์")).clicked() {
                actions.push(Action::ShowInFolder(p.clone()));
                ui.close();
            }
            if ui.button(t("Copy file path", "คัดลอกที่อยู่ไฟล์")).clicked() {
                actions.push(Action::CopyPath(p.clone()));
                ui.close();
            }
        }
        if let Some(bpm) = job.music.as_ref().and_then(|m| m.bpm) {
            // The ratios tempo detection usually misses by.
            for by in [0.5, 0.75, 4.0 / 3.0, 2.0] {
                let to = (bpm * by).round();
                if !(50.0..=220.0).contains(&to) {
                    continue;
                }
                if ui.button(tf(format!("Set tempo to {to} BPM"), format!("เปลี่ยนเทมโปเป็น {to} BPM"))).clicked() {
                    actions.push(Action::ScaleBpm(job.id, by));
                    ui.close();
                }
            }
        }
        if job.selection.is_some() && ui.button(t("Clear selection", "ล้างช่วงที่เลือก")).clicked() {
            job.selection = None;
            ui.close();
        }
        if job.item.origin.starts_with("http") && ui.button(t("Open source page", "เปิดหน้าต้นทาง")).clicked() {
            actions.push(Action::Open(job.item.origin.clone()));
            ui.close();
        }
    });

    // Times under the waveform.
    ui.horizontal(|ui| {
        let small = |s: String| RichText::new(s).small().color(MUTED);
        match playing_pos {
            Some(p) => ui.label(small(format!("{} / {}", util::fmt_time(p), util::fmt_time(dur)))),
            None => ui.label(small(util::fmt_time(dur))),
        };
        if let Some((a, b)) = job.selection {
            ui.label(
                RichText::new({
                    let (a, b, len) = (util::fmt_time_ms(a), util::fmt_time_ms(b), b - a);
                    tf(format!("Selection {a} – {b} ({len:.2} s)"), format!("ช่วงที่เลือก {a} – {b} ({len:.2} วินาที)"))
                })
                .small()
                .color(ACCENT),
            );
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(small(format!("{} · {} Hz", job.file_name(), peaks.sample_rate)));
        });
    });
}

fn pill(painter: &egui::Painter, pos: Pos2, align: Align2, text: &str) {
    let galley = painter.layout_no_wrap(text.to_string(), FontId::proportional(11.5), TEXT);
    let size = galley.size() + vec2(12.0, 4.0);
    let rect = align.anchor_size(pos, size);
    painter.rect_filled(rect, 5, Color32::from_black_alpha(190));
    painter.galley(rect.min + vec2(6.0, 2.0), galley, TEXT);
}

fn short_path(p: &Path, max: usize) -> String {
    let s = p.display().to_string();
    if s.chars().count() <= max {
        return s;
    }
    let tail: String = s.chars().rev().take(max - 1).collect::<Vec<_>>().into_iter().rev().collect();
    format!("…{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One frame of a card, without a window: the texts drawn, with where they are.
    fn frame(ctx: &egui::Context, job: &mut Job, events: Vec<egui::Event>, actions: &mut Vec<Action>) -> Vec<(String, Rect)> {
        fn texts(s: &egui::Shape, out: &mut Vec<(String, Rect)>) {
            match s {
                egui::Shape::Text(t) => out.push((t.galley.job.text.clone(), t.visual_bounding_rect())),
                egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
                _ => {}
            }
        }
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 800.0))),
            events,
            ..Default::default()
        };
        let drawn = ctx.run_ui(input, |ui| card(ui, job, None, false, true, actions));
        let mut out = Vec::new();
        drawn.shapes.iter().for_each(|s| texts(&s.shape, &mut out));
        out
    }

    fn click(at: Pos2, button: egui::PointerButton) -> Vec<Vec<egui::Event>> {
        let press = |pressed| egui::Event::PointerButton { pos: at, button, pressed, modifiers: Default::default() };
        vec![vec![egui::Event::PointerMoved(at)], vec![press(true)], vec![press(false)], vec![], vec![]]
    }

    #[test]
    fn tempo_and_key_on_the_card() {
        let ctx = egui::Context::default();
        setup_style(&ctx);
        let entry = Entry {
            title: "Song".into(),
            artist: "A very long list of artists, ".repeat(20),
            path: "song.mp3".into(),
            origin: String::new(),
            format_desc: "MP3 320 kbps".into(),
            source_desc: None,
            matched: None,
            added: 0,
            music: Some(Music { bpm: Some(128.0), key: Some("F#m".into()), camelot: Some("11A".into()), key_confidence: 0.2 }),
        };
        let mut job = Job::from_library(1, &entry);
        job.peaks = Some(Arc::new(Peaks {
            min: vec![-0.5; 2000],
            max: vec![0.5; 2000],
            rms: vec![0.2; 2000],
            duration: 10.0,
            sample_rate: 44_100,
            channels: 2,
            peak: 0.5,
        }));
        let mut actions = Vec::new();

        frame(&ctx, &mut job, vec![], &mut actions);
        let drawn = frame(&ctx, &mut job, vec![], &mut actions);
        let find = |all: &[(String, Rect)], what: &str| all.iter().find(|(s, _)| s == what).map(|(_, r)| *r);
        assert!(find(&drawn, "128 BPM").is_some(), "{drawn:?}");
        // Unsure, and still on the card despite all those artists.
        assert!(find(&drawn, "F#m?").unwrap().right() < 900.0);

        // Right-click the waveform and pick another tempo.
        let mut menu = Vec::new();
        for ev in click(pos2(500.0, 110.0), egui::PointerButton::Secondary) {
            menu = frame(&ctx, &mut job, ev, &mut actions);
        }
        for tempo in ["64", "96", "171"] {
            assert!(find(&menu, &format!("Set tempo to {tempo} BPM")).is_some(), "{menu:?}");
        }
        assert!(find(&menu, "Set tempo to 256 BPM").is_none());
        let at = find(&menu, "Set tempo to 96 BPM").unwrap().center();
        for ev in click(at, egui::PointerButton::Primary) {
            frame(&ctx, &mut job, ev, &mut actions);
        }
        assert!(matches!(actions[..], [Action::ScaleBpm(1, by)] if by == 0.75));
    }
}
