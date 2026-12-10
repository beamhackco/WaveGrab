#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod dragout;
mod i18n;
mod library;
mod music;
mod pipeline;
mod player;
mod resolve;
mod settings;
mod tools;
mod util;
mod waveform;
mod ytmusic;

use eframe::egui;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(cmd) = args.first().filter(|a| a.starts_with("--")) {
        attach_console();
        std::process::exit(cli(cmd, &args[1..]));
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("WaveGrab")
            .with_inner_size([1040.0, 760.0])
            .with_min_inner_size([760.0, 520.0])
            .with_icon(Arc::new(icon())),
        ..Default::default()
    };
    eframe::run_native("WaveGrab", options, Box::new(|cc| Ok(Box::new(app::WaveGrabApp::new(cc)))))
}

/// The window icon until the exe's own icon is applied (made by scripts/make_icon.py).
fn icon() -> egui::IconData {
    egui::IconData { rgba: include_bytes!("../assets/icon-64.rgba").to_vec(), width: 64, height: 64 }
}

fn attach_console() {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

/// Headless commands, handy for checking the pieces without the window.
fn cli(cmd: &str, rest: &[String]) -> i32 {
    let arg = rest.join(" ");
    match cmd {
        "--tools" => {
            let t = tools::Tools::detect();
            println!("home:  {}", util::app_home().display());
            println!("tools: {}", t.summary());
            println!("ready: {}  missing: {:?}", t.ready(), t.missing());
            0
        }
        "--resolve" => {
            let t = tools::Tools::detect();
            for input in resolve::split_inputs(&arg) {
                match resolve::resolve(&input, &t) {
                    Ok(items) => {
                        for i in items {
                            println!(
                                "{} — {} [{}] cover={} src={:?}",
                                i.artist,
                                i.title,
                                i.duration.map(util::fmt_time).unwrap_or_default(),
                                i.cover_url.is_some(),
                                i.source
                            );
                        }
                    }
                    Err(e) => {
                        eprintln!("error: {e}");
                        return 1;
                    }
                }
            }
            0
        }
        "--search" => {
            // What the search list under the link box shows: `--search <name>` or `--search videos <name>`.
            let (videos, q) = match arg.strip_prefix("videos ") {
                Some(q) => (true, q),
                None => (false, arg.as_str()),
            };
            match ytmusic::search(q, !videos) {
                Ok(list) => {
                    for c in list.iter().take(app::SEARCH_ROWS) {
                        let item = resolve::Item::from_candidate(c);
                        let uploader = c.names().uploader;
                        println!(
                            "{} — {}{}{} [{}] {}",
                            item.artist,
                            item.title,
                            item.album.map(|a| format!(" · {a}")).unwrap_or_default(),
                            uploader.map(|u| format!(" · uploaded by {u}")).unwrap_or_default(),
                            item.duration.map(util::fmt_time).unwrap_or_default(),
                            item.origin
                        );
                    }
                    0
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    1
                }
            }
        }
        "--match" => {
            let t = tools::Tools::detect();
            for input in resolve::split_inputs(&arg) {
                let items = match resolve::resolve(&input, &t) {
                    Ok(i) => i,
                    Err(e) => {
                        eprintln!("error: {e}");
                        return 1;
                    }
                };
                for i in items.iter().take(12) {
                    if let resolve::ItemSource::Match { artists, free_text } = &i.source {
                        match ytmusic::find(&i.title, artists, i.duration, *free_text) {
                            Ok(m) => println!(
                                "{:.2}{} {} — {}  =>  {} — {} [{}] https://music.youtube.com/watch?v={}",
                                m.score,
                                if m.low_confidence() { " LOW" } else { "" },
                                i.artist,
                                i.title,
                                m.candidate.artists,
                                m.candidate.title,
                                m.candidate.duration.map(util::fmt_time).unwrap_or_default(),
                                m.candidate.video_id
                            ),
                            Err(e) => println!("MISS {} — {}: {e}", i.artist, i.title),
                        }
                    }
                }
            }
            0
        }
        "--peaks" => match waveform::analyze(std::path::Path::new(&arg)) {
            Ok((p, mono)) => {
                println!(
                    "duration {:.3}s  rate {}  channels {}  blocks {}  peak {:.3}",
                    p.duration,
                    p.sample_rate,
                    p.channels,
                    p.len(),
                    p.peak
                );
                let start = std::time::Instant::now();
                let m = music::detect(&mono, p.sample_rate);
                println!(
                    "{}  key {} {}  ({:.0}% sure)  took {:.2}s",
                    m.bpm_text().unwrap_or("no tempo".into()),
                    m.key.as_deref().unwrap_or("none"),
                    m.camelot.as_deref().unwrap_or(""),
                    m.key_confidence * 100.0,
                    start.elapsed().as_secs_f32()
                );
                0
            }
            Err(e) => {
                eprintln!("error: {e}");
                1
            }
        },
        "--grab" => {
            // --grab <link or search>: full pipeline with the saved settings.
            let t = Arc::new(tools::Tools::detect());
            if !t.ready() {
                eprintln!("tools missing: {:?}", t.missing());
                return 2;
            }
            let mut s = settings::Settings::load();
            // Overrides so a test run doesn't touch the saved settings or download folder.
            if let Ok(dir) = std::env::var("WAVEGRAB_OUT") {
                s.output_dir = dir.into();
            }
            match std::env::var("WAVEGRAB_FORMAT").as_deref() {
                Ok("mp3") => s.format = settings::Format::Mp3,
                Ok("wav") => s.format = settings::Format::Wav,
                _ => {}
            }
            match std::env::var("WAVEGRAB_QUALITY").as_deref() {
                Ok("f32") => s.wav_depth = settings::WavDepth::Float32,
                Ok("s24") => s.wav_depth = settings::WavDepth::Int24,
                Ok("s16") => s.wav_depth = settings::WavDepth::Int16,
                Ok("320") => s.mp3_quality = settings::Mp3Quality::Cbr320,
                Ok("v0") => s.mp3_quality = settings::Mp3Quality::V0,
                Ok("192") => s.mp3_quality = settings::Mp3Quality::Cbr192,
                _ => {}
            }
            if std::env::var("WAVEGRAB_RATE").as_deref() == Ok("44100") {
                s.sample_rate = settings::SampleRate::Hz44100;
            }
            let mut code = 0;
            for input in resolve::split_inputs(&arg) {
                let items = match resolve::resolve(&input, &t) {
                    Ok(i) => i,
                    Err(e) => {
                        eprintln!("error: {e}");
                        return 1;
                    }
                };
                for item in items {
                    let spec = pipeline::JobSpec {
                        item,
                        opts: s.output_options(),
                        out_dir: s.output_dir.clone(),
                        cookies: s.cookies,
                        embed_cover: s.embed_cover,
                    };
                    let failed = std::cell::Cell::new(false);
                    pipeline::run(spec, t.clone(), Arc::new(AtomicBool::new(false)), &|ev| match ev {
                        pipeline::JobEvent::Stage(s, Some(p)) if p < 1.0 && !((p * 100.0) as u32).is_multiple_of(25) => {
                            let _ = s;
                        }
                        pipeline::JobEvent::Done { path, peaks } => {
                            println!("DONE {}  waveform: {}", path.display(), match &peaks {
                                Ok(p) => format!("{:.1}s, {} blocks", p.duration, p.len()),
                                Err(e) => e.clone(),
                            });
                        }
                        pipeline::JobEvent::Failed(e) => {
                            failed.set(true);
                            println!("FAILED {e}");
                        }
                        other => println!("{other:?}"),
                    });
                    if failed.get() {
                        code = 1;
                    }
                }
            }
            code
        }
        "--convert" => {
            // --convert <file> <out-dir> <wav|mp3> <f32|s24|s16|320|v0|256|192|128> <orig|44100|48000> [cover]
            let t = tools::Tools::detect();
            let get = |i: usize| rest.get(i).map(String::as_str).unwrap_or("");
            let mut o = settings::Settings::default().output_options();
            o.format = if get(2) == "mp3" { settings::Format::Mp3 } else { settings::Format::Wav };
            match get(3) {
                "s24" => o.wav_depth = settings::WavDepth::Int24,
                "s16" => o.wav_depth = settings::WavDepth::Int16,
                "v0" => o.mp3_quality = settings::Mp3Quality::V0,
                "256" => o.mp3_quality = settings::Mp3Quality::Cbr256,
                "192" => o.mp3_quality = settings::Mp3Quality::Cbr192,
                "128" => o.mp3_quality = settings::Mp3Quality::Cbr128,
                _ => {}
            }
            o.sample_rate = match get(4) {
                "44100" => settings::SampleRate::Hz44100,
                "48000" => settings::SampleRate::Hz48000,
                _ => settings::SampleRate::Original,
            };
            let cover = rest.get(5).map(std::path::PathBuf::from);
            match pipeline::convert_file(&t, std::path::Path::new(get(0)), std::path::Path::new(get(1)), &o, cover.as_deref()) {
                Ok(p) => {
                    println!("{}", p.display());
                    0
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    1
                }
            }
        }
        "--slice" => {
            // --slice <file> <start> <end>
            let t = tools::Tools::detect();
            let (Some(f), Some(a), Some(b)) = (rest.first(), rest.get(1), rest.get(2)) else {
                eprintln!("usage: --slice <file> <start> <end>");
                return 2;
            };
            let src = std::path::Path::new(f);
            let dir = src.parent().unwrap_or(std::path::Path::new(".")).join("Slices");
            match pipeline::export_slice(&t, src, a.parse().unwrap_or(0.0), b.parse().unwrap_or(1.0), settings::WavDepth::Float32, &dir) {
                Ok(p) => {
                    println!("{}", p.display());
                    0
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    1
                }
            }
        }
        _ => {
            eprintln!("unknown option {cmd}. Options: --tools, --resolve <link>, --search [videos] <name>, --match <link>, --peaks <file>, --grab <link>, --slice <file> <start> <end>");
            2
        }
    }
}
