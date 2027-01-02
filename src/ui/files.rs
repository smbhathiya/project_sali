//! A file in a chat: what it is, how far it has got, and what you can do with it.

use super::theme::{self, icon, muted, strong};
use crate::format::bytes;
use crate::lan::{Key, Lan, Message, Progress, Progressing, Shared, To};
use eframe::egui::{Align, Color32, Frame, Label, Layout, Margin, Sense, Stroke, Ui, vec2};
use crate::memo::{self, Player};
use std::path::PathBuf;
use std::sync::atomic::Ordering::SeqCst;

pub enum Act {
    Accept(Key, String),
    Decline(Key, String),
    Stop(Key, String),
    StopSharing(String),
    Show(PathBuf),
    Play(PathBuf),
    Quiet,
}

fn ending(name: &str) -> String {
    let end = name.rsplit_once('.').map_or("", |(_, end)| end);
    end.to_lowercase()
}

pub fn picture(name: &str) -> char {
    match ending(name).as_str() {
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "heic" | "svg" => icon::PHOTO,
        "mp4" | "mkv" | "mov" | "avi" | "webm" | "wmv" => icon::VIDEO,
        "mp3" | "wav" | "flac" | "m4a" | "ogg" | "aac" => icon::MUSIC,
        "zip" | "rar" | "7z" | "gz" | "tar" => icon::ZIP,
        _ if is_program(name) => icon::APP,
        _ => icon::PAGE,
    }
}

/// Opening one of these can change the PC.
fn is_program(name: &str) -> bool {
    const ENDS: [&str; 22] = [
        "exe", "msi", "bat", "cmd", "com", "scr", "ps1", "vbs", "vbe", "js", "jse", "wsf", "hta",
        "lnk", "reg", "jar", "msix", "appx", "cpl", "pif", "url", "iso",
    ];
    ENDS.contains(&ending(name).as_str())
}

fn percent(done: u64, size: u64) -> f32 {
    if size == 0 {
        return 1.0;
    }
    (done as f64 / size as f64).min(1.0) as f32
}

fn bar(ui: &mut Ui, part: f32) {
    let c = theme::colors(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
    ui.painter().rect_filled(rect, 3, c.card_alt);
    let mut done = rect;
    done.set_width((rect.width() * part).max(6.0));
    ui.painter().rect_filled(done, 3, c.accent);
}

fn moving(ui: &mut Ui, p: &Progress, size: u64) {
    let done = p.done.load(SeqCst);
    let part = percent(done, size);
    bar(ui, part);
    let speed = bytes(p.speed());
    ui.label(muted(format!(
        "{:.0}% of {}, {speed} each second",
        part * 100.0,
        bytes(size)
    )));
}

/// What happened to your file, in words.
fn sent(f: &Shared, to: To) -> (char, String) {
    let (got, all) = (f.got.len(), f.to.len().max(f.got.len()));
    match to {
        To::Person(_) if got > 0 => (icon::CHECK, "Received".into()),
        To::Person(_) if !f.declined.is_empty() => (icon::CLOSE, "Declined".into()),
        _ if f.to.is_empty() && got == 0 => (icon::BLOCK, "You stopped sharing this".into()),
        To::Person(_) => (icon::CLOCK, "Waiting for them to accept".into()),
        To::Everyone if f.to.is_empty() => (icon::CHECK, format!("Received by {got}")),
        To::Everyone => {
            let no = match f.declined.len() {
                0 => String::new(),
                n => format!(", {n} declined"),
            };
            (icon::GROUP, format!("Received by {got} of {all}{no}"))
        }
    }
}

/// Play or stop, for a voice message that is on this PC.
fn player(ui: &mut Ui, f: &Shared, player: &Player, act: &mut Option<Act>) {
    let ready = m_is_here(f) && memo::is_voice(&f.name);
    let Some(path) = f.path.as_ref().filter(|p| ready && p.exists()) else {
        return;
    };
    if player.is_playing(path) {
        if theme::filled(ui, icon::STOP, "Stop", true).clicked() {
            *act = Some(Act::Quiet);
        }
    } else {
        let text = format!("Play {}", memo::length(memo::seconds(f.size)));
        if theme::filled(ui, icon::PLAY, &text, true).clicked() {
            *act = Some(Act::Play(path.clone()));
        }
    }
}

/// Your own file, or one that came completely.
fn m_is_here(f: &Shared) -> bool {
    matches!(f.state, Progressing::Saved | Progressing::Offered)
}

pub fn show(
    ui: &mut Ui,
    lan: &Lan,
    m: &Message,
    f: &Shared,
    to: To,
    name: &str,
    sound: &Player,
) -> Option<Act> {
    let c = theme::colors(ui);
    let mut act = None;
    let id = || m.id.clone();
    let line = if m.from.is_none() { c.accent } else { c.line };
    let draw = |ui: &mut Ui| {
        ui.set_width(272.0);
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::empty());
            ui.painter().rect_filled(rect, 11, c.accent_soft);
            ui.painter().text(
                rect.center(),
                eframe::egui::Align2::CENTER_CENTER,
                picture(&f.name),
                theme::icon_font(18.0),
                c.accent,
            );
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.add(Label::new(strong(&f.name)).truncate())
                    .on_hover_text(&f.name);
                ui.label(muted(bytes(f.size)));
            });
        });
        player(ui, f, sound, &mut act);
        let Some(from) = m.from else {
            let running: Vec<_> =
                f.to.iter()
                    .filter_map(|k| lan.progress(&m.id, *k))
                    .collect();
            if let [one] = &running[..] {
                moving(ui, one, f.size);
            } else if !running.is_empty() {
                let parts = running.iter();
                let sum: f32 = parts.map(|p| percent(p.done.load(SeqCst), f.size)).sum();
                bar(ui, sum / running.len() as f32);
                let speed = bytes(running.iter().map(|p| p.speed()).sum());
                let n = running.len();
                ui.label(muted(format!("Sending to {n} people, {speed} each second")));
            }
            if running.is_empty() || to == To::Everyone {
                let (picture, text) = sent(f, to);
                theme::icon_line(ui, picture, c.muted, muted(text));
            }
            let finished = f.to.iter().all(|k| f.got.contains(k));
            if !finished && theme::subtle_button(ui, icon::STOP, "Stop sharing").clicked() {
                act = Some(Act::StopSharing(id()));
            }
            return;
        };
        match &f.state {
            Progressing::Getting => {
                match lan.progress(&m.id, from) {
                    Some(p) => moving(ui, &p, f.size),
                    None => bar(ui, 0.0),
                }
                if theme::subtle_button(ui, icon::STOP, "Stop").clicked() {
                    act = Some(Act::Stop(from, id()));
                }
            }
            Progressing::Saved => {
                theme::icon_line(ui, icon::CHECK, c.good, muted("Saved in Downloads, Sali"));
                let path = f.path.as_ref().filter(|p| p.exists());
                if let Some(path) = path {
                    if theme::subtle_button(ui, icon::OPEN_FOLDER, "Show in folder").clicked() {
                        act = Some(Act::Show(path.clone()));
                    }
                } else {
                    ui.label(muted("It was moved or deleted since."));
                }
            }
            state => {
                let accept = match state {
                    Progressing::Failed(why) => {
                        theme::icon_line(ui, icon::WARNING, c.warn, muted(why));
                        "Continue"
                    }
                    Progressing::Declined => {
                        theme::icon_line(ui, icon::CLOSE, c.muted, muted("You declined this"));
                        "Accept after all"
                    }
                    _ => "Accept",
                };
                if is_program(&f.name) {
                    let text =
                        format!("This can change your PC. Open it only if you trust {name}.");
                    theme::icon_line(ui, icon::WARNING, c.warn, muted(text));
                }
                ui.horizontal(|ui| {
                    if theme::filled(ui, icon::DOWNLOAD, accept, true).clicked() {
                        act = Some(Act::Accept(from, id()));
                    }
                    if *state != Progressing::Declined
                        && theme::subtle_button(ui, icon::CLOSE, "Decline").clicked()
                    {
                        act = Some(Act::Decline(from, id()));
                    }
                });
            }
        }
    };
    let bubble = |ui: &mut Ui| {
        Frame::new()
            .fill(c.card)
            .stroke(Stroke::new(1.0, line))
            .corner_radius(15)
            .inner_margin(Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.set_max_width(272.0);
                ui.with_layout(Layout::top_down(Align::Min), draw)
            });
    };
    ui.push_id(&m.id, |ui| {
        if m.from.is_none() {
            ui.with_layout(Layout::top_down(Align::Max), bubble);
        } else {
            bubble(ui);
        }
    });
    ui.add_space(4.0);
    act
}

/// Files you chose but didn't send yet. Returns one to leave out.
pub fn chosen(ui: &mut Ui, files: &[PathBuf]) -> Option<usize> {
    let c: Color32 = theme::colors(ui).accent;
    let mut out = None;
    for (i, file) in files.iter().enumerate() {
        ui.horizontal(|ui| {
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            let (rect, _) = ui.allocate_exact_size(vec2(18.0, 28.0), Sense::empty());
            let (at, font) = (rect.center(), theme::icon_font(15.0));
            let center = eframe::egui::Align2::CENTER_CENTER;
            ui.painter().text(at, center, picture(&name), font, c);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let tip = format!("Leave out {name}");
                if theme::icon_button(ui, icon::CLOSE, &tip).clicked() {
                    out = Some(i);
                }
                if let Ok(about) = std::fs::metadata(file) {
                    ui.label(muted(bytes(about.len())));
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(Label::new(name.as_ref()).truncate());
                });
            });
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_are_told_apart() {
        assert_eq!(picture("Trip.JPG"), icon::PHOTO);
        assert_eq!(picture("photo.jpg.exe"), icon::APP);
        assert_eq!(picture("README"), icon::PAGE);
        assert_eq!(percent(0, 0), 1.0);
        assert_eq!(percent(1, 4), 0.25);
    }
}
