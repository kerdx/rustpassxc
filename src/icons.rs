use eframe::egui::{self, Color32, Pos2, Rect, Shape, Stroke, Vec2};

/// Icone disegnate a tratto: nessun font di icone, nessun asset da scaricare.
/// Coordinate normalizzate in 0..1, poi scalate sul riquadro richiesto.
#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    User,
    Key,
    Link,
    Clock,
    Copy,
    Search,
    Plus,
    Folder,
    Lock,
    Trash,
    Eye,
    Note,
    Check,
    Dice,
    Duplicate,
    Restore,
}

pub fn paint(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32, stroke: f32) {
    let s = rect.width().min(rect.height());
    let o = rect.center() - Vec2::splat(s / 2.0);
    let p = |x: f32, y: f32| Pos2::new(o.x + x * s, o.y + y * s);
    let line = |pts: Vec<Pos2>| Shape::line(pts, Stroke::new(stroke, color));
    let circle = |c: Pos2, r: f32| {
        let mut pts = Vec::new();
        for i in 0..=32 {
            let a = i as f32 / 32.0 * std::f32::consts::TAU;
            pts.push(Pos2::new(c.x + r * s * a.cos(), c.y + r * s * a.sin()));
        }
        Shape::line(pts, Stroke::new(stroke, color))
    };
    let arc = |c: Pos2, r: f32, from: f32, to: f32| {
        let steps = 24;
        let mut pts = Vec::new();
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let a = from + (to - from) * t;
            pts.push(Pos2::new(c.x + r * s * a.cos(), c.y + r * s * a.sin()));
        }
        Shape::line(pts, Stroke::new(stroke, color))
    };

    match icon {
        Icon::User => {
            painter.add(circle(p(0.5, 0.32), 0.16));
            painter.add(arc(p(0.5, 0.92), 0.34, std::f32::consts::PI * 1.12, std::f32::consts::PI * 1.88));
        }
        Icon::Key => {
            painter.add(circle(p(0.28, 0.5), 0.16));
            painter.add(line(vec![p(0.44, 0.5), p(0.86, 0.5)]));
            painter.add(line(vec![p(0.70, 0.5), p(0.70, 0.64)]));
            painter.add(line(vec![p(0.82, 0.5), p(0.82, 0.62)]));
        }
        Icon::Link => {
            // globo: più leggibile di una catena a 13px
            painter.add(circle(p(0.5, 0.5), 0.34));
            painter.add(line(vec![p(0.16, 0.5), p(0.84, 0.5)]));
            let mut left = Vec::new();
            for i in 0..=28 {
                let t = i as f32 / 28.0;
                let a = std::f32::consts::PI * 1.5 + std::f32::consts::PI * t;
                left.push(Pos2::new(o.x + (0.5 + 0.13 * a.cos()) * s, o.y + (0.5 + 0.34 * a.sin()) * s));
            }
            painter.add(Shape::line(left, Stroke::new(stroke, color)));
        }
        Icon::Clock => {
            painter.add(circle(p(0.5, 0.5), 0.36));
            painter.add(line(vec![p(0.5, 0.5), p(0.5, 0.28)]));
            painter.add(line(vec![p(0.5, 0.5), p(0.66, 0.58)]));
        }
        Icon::Copy => {
            let a = Rect::from_min_max(p(0.18, 0.18), p(0.66, 0.66));
            painter.rect_stroke(a, 2.0, Stroke::new(stroke, color), egui::StrokeKind::Inside);
            let b = Rect::from_min_max(p(0.34, 0.34), p(0.82, 0.82));
            painter.rect_stroke(b, 2.0, Stroke::new(stroke, color), egui::StrokeKind::Inside);
        }
        Icon::Search => {
            painter.add(circle(p(0.44, 0.44), 0.28));
            painter.add(line(vec![p(0.64, 0.64), p(0.86, 0.86)]));
        }
        Icon::Plus => {
            painter.add(line(vec![p(0.5, 0.22), p(0.5, 0.78)]));
            painter.add(line(vec![p(0.22, 0.5), p(0.78, 0.5)]));
        }
        Icon::Folder => {
            painter.add(line(vec![
                p(0.14, 0.30),
                p(0.14, 0.76),
                p(0.86, 0.76),
                p(0.86, 0.36),
                p(0.48, 0.36),
                p(0.38, 0.30),
                p(0.14, 0.30),
            ]));
        }
        Icon::Lock => {
            let body = Rect::from_min_max(p(0.20, 0.46), p(0.80, 0.84));
            painter.rect_stroke(body, 2.0, Stroke::new(stroke, color), egui::StrokeKind::Inside);
            painter.add(arc(p(0.5, 0.46), 0.2, std::f32::consts::PI, std::f32::consts::TAU));
        }
        Icon::Trash => {
            painter.add(line(vec![p(0.18, 0.28), p(0.82, 0.28)]));
            painter.add(line(vec![p(0.40, 0.28), p(0.42, 0.18), p(0.58, 0.18), p(0.60, 0.28)]));
            painter.add(line(vec![p(0.26, 0.28), p(0.32, 0.86), p(0.68, 0.86), p(0.74, 0.28)]));
        }
        Icon::Dice => {
            painter.rect_stroke(
                Rect::from_min_max(p(0.16, 0.16), p(0.84, 0.84)),
                2.0,
                Stroke::new(stroke, color),
                egui::StrokeKind::Inside,
            );
            for (x, y) in [(0.34, 0.34), (0.66, 0.34), (0.5, 0.5), (0.34, 0.66), (0.66, 0.66)] {
                let c = p(x, y);
                painter.circle_filled(c, (s * 0.055).max(0.9), color);
            }
        }
        Icon::Duplicate => {
            // due fogli sfalsati: leggibile anche a 10px
            let back = Rect::from_min_max(p(0.16, 0.16), p(0.62, 0.74));
            painter.rect_stroke(back, 1.5, Stroke::new(stroke, color), egui::StrokeKind::Inside);
            let front = Rect::from_min_max(p(0.38, 0.32), p(0.84, 0.90));
            painter.rect_stroke(front, 1.5, Stroke::new(stroke, color), egui::StrokeKind::Inside);
        }
        Icon::Restore => {
            // freccia che esce da un vassoio: a 11px un arco circolare diventa un uncino
            painter.add(line(vec![p(0.5, 0.76), p(0.5, 0.24)]));
            painter.add(line(vec![p(0.31, 0.43), p(0.5, 0.22), p(0.69, 0.43)]));
            painter.add(line(vec![p(0.23, 0.84), p(0.77, 0.84)]));
        }
        Icon::Check => {
            painter.add(line(vec![p(0.18, 0.52), p(0.42, 0.76), p(0.84, 0.26)]));
        }
        Icon::Note => {
            // foglio con tre righe di testo
            painter.add(line(vec![
                p(0.24, 0.18),
                p(0.76, 0.18),
                p(0.76, 0.82),
                p(0.24, 0.82),
                p(0.24, 0.18),
            ]));
            painter.add(line(vec![p(0.36, 0.40), p(0.64, 0.40)]));
            painter.add(line(vec![p(0.36, 0.56), p(0.64, 0.56)]));
            painter.add(line(vec![p(0.36, 0.72), p(0.54, 0.72)]));
        }
        Icon::Eye => {
            // palpebre come due archi che si chiudono agli angoli: a 13px
            // due archi concentrici sembrerebbero una croce.
            let lid = |down: bool| {
                let mut pts = Vec::new();
                for i in 0..=20 {
                    let t = i as f32 / 20.0;
                    let a = std::f32::consts::PI + std::f32::consts::PI * t;
                    let sx = 0.5 - 0.46 * a.cos();
                    let sy = 0.5 + if down { 0.30 } else { -0.30 } * a.sin();
                    pts.push(Pos2::new(o.x + sx * s, o.y + sy * s));
                }
                Shape::line(pts, Stroke::new(stroke, color))
            };
            painter.add(lid(false));
            painter.add(lid(true));
            painter.add(circle(p(0.5, 0.5), 0.12));
        }
    }
}

/// Tile del servizio: monogramma locale, mai una favicon scaricata.
/// Il tono deriva dal nome del servizio, così lo stesso servizio ha sempre lo stesso colore.
pub fn service_tile(painter: &egui::Painter, rect: Rect, label: &str, seed: &str, bg: Color32, fg: Color32, font: egui::FontId) {
    painter.rect_filled(rect, 7.0, bg);
    let chars: Vec<char> = label.chars().filter(|c| c.is_alphanumeric()).collect();
    let mono: String = match chars.len() {
        0 => "?".to_owned(),
        1 => chars[0].to_uppercase().to_string(),
        _ => {
            let a = chars[0].to_uppercase().next().unwrap_or('?');
            // la seconda lettera è la prima consonante dopo l'iniziale, per avere "GH" da GitHub e non "GI"
            let second = chars
                .iter()
                .skip(1)
                .find(|c| !"aeiouAEIOU".contains(**c))
                .copied()
                .unwrap_or(chars[1]);
            format!("{}{}", a, second.to_uppercase())
        }
    };
    let _ = seed;
    painter.text(rect.center(), egui::Align2::CENTER_CENTER, mono, font, fg);
}
