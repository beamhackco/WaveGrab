//! Test helper: a window that accepts dropped files the way a DAW does (CF_HDROP via
//! OLE) and logs each path to the file named by DROP_LOG.

use eframe::egui;

fn main() -> eframe::Result {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Drop target (test)")
            .with_inner_size([520.0, 300.0])
            .with_position([1180.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native("droptarget", opts, Box::new(|_| Ok(Box::new(Target::default()))))
}

#[derive(Default)]
struct Target {
    dropped: Vec<String>,
}

impl eframe::App for Target {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let files = ui.ctx().input(|i| i.raw.dropped_files.clone());
        for f in files {
            {
                let p = f.path().to_path_buf();
                let line = format!("{} ({} bytes)", p.display(), std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0));
                if let Ok(log) = std::env::var("DROP_LOG") {
                    use std::io::Write;
                    if let Ok(mut fh) = std::fs::OpenOptions::new().create(true).append(true).open(log) {
                        let _ = writeln!(fh, "{line}");
                    }
                }
                self.dropped.push(line);
            }
        }
        let hovering = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading(if hovering { "Release to drop" } else { "Drop files here" });
            for d in &self.dropped {
                ui.label(d);
            }
        });
    }
}
