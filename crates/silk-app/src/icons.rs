//! Chrome icons, drawn with lines so they follow the theme colors. They are
//! designed on a 20 x 20 grid and scale to the square they are given
//! (20 px in the activity bar, 16 px in rows). See DESIGN.md.

use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, pos2};

const GRID: f32 = 20.0;
const STROKE_WIDTH: f32 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Files,
    Search,
    Close,
}

pub fn paint(painter: &Painter, square: Rect, icon: Icon, color: Color32) {
    painter.extend(shapes(square, icon, color));
}

fn shapes(square: Rect, icon: Icon, color: Color32) -> Vec<Shape> {
    let stroke = Stroke::new(STROKE_WIDTH, color);
    let scale = square.width().min(square.height()) / GRID;
    let at = |x: f32, y: f32| -> Pos2 { square.min + pos2(x, y).to_vec2() * scale };
    let line = |points: &[(f32, f32)]| {
        Shape::line(points.iter().map(|&(x, y)| at(x, y)).collect(), stroke)
    };
    match icon {
        Icon::Files => vec![
            // The page in front.
            Shape::closed_line(
                [(3.5, 6.5), (13.5, 6.5), (13.5, 17.5), (3.5, 17.5)]
                    .map(|(x, y)| at(x, y))
                    .to_vec(),
                stroke,
            ),
            // The page behind, with its folded corner.
            line(&[
                (6.5, 6.5),
                (6.5, 2.5),
                (12.5, 2.5),
                (16.5, 6.5),
                (16.5, 14.5),
                (13.5, 14.5),
            ]),
            line(&[(12.5, 2.5), (12.5, 6.5), (16.5, 6.5)]),
        ],
        Icon::Close => vec![
            line(&[(5.0, 5.0), (15.0, 15.0)]),
            line(&[(15.0, 5.0), (5.0, 15.0)]),
        ],
        Icon::Search => vec![
            Shape::circle_stroke(at(8.5, 8.5), 5.5 * scale, stroke),
            line(&[(12.5, 12.5), (17.0, 17.0)]),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ICONS: [Icon; 3] = [Icon::Files, Icon::Search, Icon::Close];

    #[test]
    fn every_icon_stays_inside_its_square_at_both_grid_sizes() {
        for size in [16.0, 20.0] {
            let square = Rect::from_min_size(pos2(30.0, 50.0), eframe::egui::vec2(size, size));
            for icon in ICONS {
                let shapes = shapes(square, icon, Color32::WHITE);
                assert!(!shapes.is_empty(), "{icon:?}");
                for shape in shapes {
                    let bounds = shape.visual_bounding_rect();
                    assert!(
                        square.expand(0.5).contains_rect(bounds),
                        "{icon:?} at {size}: {bounds:?} leaves {square:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_icons_are_drawn_differently() {
        let square = Rect::from_min_size(Pos2::ZERO, eframe::egui::vec2(20.0, 20.0));
        let files = shapes(square, Icon::Files, Color32::WHITE);
        let search = shapes(square, Icon::Search, Color32::WHITE);
        assert_ne!(files, search);
    }
}
