mod activity_bar;
mod app;
mod bottom_panel;
mod commands;
mod dialogs;
mod editor_view;
mod explorer;
mod file_dialog;
mod file_tree;
mod find_bar;
mod fonts;
mod fs_ops;
mod icons;
mod menu;
mod modal;
mod palette;
mod reveal;
mod settings;
mod sidebar;
mod split;
mod status_bar;
mod syntax;
mod tab_bar;
#[cfg(test)]
mod test_support;
mod theming;
mod title_bar;
mod tree_menu;
mod unsaved;
mod window_controls;
mod window_frame;
mod workspace;

use std::path::PathBuf;

use app::SilkApp;
use eframe::egui::ViewportBuilder;

const WINDOW_TITLE: &str = "Silk";
const WINDOW_SIZE: [f32; 2] = [1100.0, 720.0];
const WINDOW_MIN_SIZE: [f32; 2] = [480.0, 320.0];

fn main() -> eframe::Result {
    let paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title(WINDOW_TITLE)
            .with_decorations(false)
            .with_inner_size(WINDOW_SIZE)
            .with_min_inner_size(WINDOW_MIN_SIZE),
        ..Default::default()
    };
    eframe::run_native(
        WINDOW_TITLE,
        options,
        Box::new(|cc| {
            Ok(Box::new(SilkApp::with_settings(
                &cc.egui_ctx,
                paths,
                settings::default_path(),
            )))
        }),
    )
}
