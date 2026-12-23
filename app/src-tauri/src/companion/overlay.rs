//! What is drawn over the screen: a frame around what is shared, the agent's marks and its cursor.

use super::platform::{Desktop, Handle, Piece, Rect, geometry};

const LINE: i32 = 3;

/// A frame just outside `around`, without what `above` covers.
fn frame(around: Rect, above: &[Rect]) -> Vec<Piece> {
    let Rect { x, y, w, h } = around;
    let sides = [
        Rect::new(x - LINE, y - LINE, w + 2 * LINE, LINE),
        Rect::new(x - LINE, y + h, w + 2 * LINE, LINE),
        Rect::new(x - LINE, y, LINE, h),
        Rect::new(x + w, y, LINE, h),
    ];
    let mut shown = sides.to_vec();
    for cover in above {
        shown = shown.into_iter().flat_map(|side| geometry::subtract(side, *cover)).collect();
    }
    shown.into_iter().map(Piece::Strip).collect()
}

/// What the session wants drawn, without where it is.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Wanted {
    pub shared: Vec<Handle>,
    pub marks: Vec<(super::platform::Control, String)>,
    pub cursor: Option<super::platform::Control>,
    pub agent: String,
}

impl Wanted {
    pub fn is_empty(&self) -> bool {
        self.shared.is_empty() && self.marks.is_empty() && self.cursor.is_none()
    }
}

/// Where everything is right now. A control or window that cannot be seen has no piece.
pub fn pieces(desktop: &dyn Desktop, wanted: &Wanted) -> (Vec<Piece>, Vec<Rect>) {
    let mut out = vec![];
    let mut marked = vec![];
    for handle in &wanted.shared {
        let shown = *handle == Handle::Screen || desktop.window(*handle).is_some_and(|w| w.visible);
        if let Some(around) = desktop.bounds(*handle).filter(|_| shown) {
            // The screen's own frame is drawn just inside its edge.
            let around = if *handle == Handle::Screen { Rect::new(around.x + 4, around.y + 4, around.w - 8, around.h - 8) } else { around };
            out.extend(frame(around, &desktop.above(*handle)));
        }
    }
    for (control, label) in &wanted.marks {
        let Some(at) = desktop.place(control) else { continue };
        out.extend(frame(Rect::new(at.x - 3, at.y - 3, at.w + 6, at.h + 6), &[]));
        out.push(Piece::Label { x: at.x + at.w + 12, y: at.y, text: label.clone() });
        marked.push(at);
    }
    if let Some(at) = wanted.cursor.as_ref().and_then(|control| desktop.place(control)) {
        let (x, y) = at.center();
        out.push(Piece::Cursor { x, y });
        out.push(Piece::Label { x: x + 16, y: y + 18, text: wanted.agent.clone() });
    }
    (out, marked)
}

/// Where the island goes on `screen` so that it covers none of `marks`: the middle of the top,
/// else the nearest free place along it.
pub fn island_x(screen: Rect, island: (i32, i32), top: i32, marks: &[Rect]) -> i32 {
    let (w, h) = island;
    let middle = screen.x + (screen.w - w) / 2;
    let (low, high) = (screen.x + 8, screen.x + screen.w - w - 8);
    let gap = 24;
    let free = |x: i32| {
        marks.iter().all(|m| m.y > screen.y + top + h + gap || m.y + m.h < screen.y + top || m.x > x + w + gap || m.x + m.w + gap < x)
    };
    let mut places = vec![middle];
    for m in marks {
        places.push(m.x - w - gap - 1);
        places.push(m.x + m.w + gap + 1);
    }
    places.push(low);
    places.push(high);
    places
        .into_iter()
        .filter(|x| (low..=high.max(low)).contains(x) && free(*x))
        .min_by_key(|x| (x - middle).abs())
        .unwrap_or(middle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::companion::platform::{Do, fake::Fake};

    #[test]
    fn the_island_moves_aside_only_when_it_must() {
        let screen = Rect::new(0, 0, 1920, 1080);
        let size = (540, 200);
        assert_eq!(island_x(screen, size, 10, &[]), 690);
        assert_eq!(island_x(screen, size, 10, &[Rect::new(900, 600, 50, 20)]), 690, "a mark further down");
        let mark = Rect::new(900, 100, 60, 20);
        let x = island_x(screen, size, 10, &[mark]);
        assert!(x + 540 < mark.x || x > mark.x + mark.w, "{x}");
        assert!((8..=1920 - 540 - 8).contains(&x));
        // The second monitor is to the left.
        let left = Rect::new(-1920, 0, 1920, 1080);
        assert_eq!(island_x(left, size, 10, &[]), -1230);
        // Nowhere to go: it stays in the middle.
        let wall: Vec<Rect> = (0..20).map(|i| Rect::new(i * 100, 50, 90, 20)).collect();
        assert_eq!(island_x(screen, size, 10, &wall), 690);
    }

    #[test]
    fn a_frame_is_not_drawn_over_what_covers_the_window() {
        let window = Rect::new(100, 100, 400, 300);
        assert_eq!(frame(window, &[]).len(), 4);
        let left = frame(window, &[Rect::new(0, 0, 300, 1000)]);
        assert!(left.iter().all(|p| matches!(p, Piece::Strip(r) if r.x >= 300)), "{left:?}");
        assert!(frame(window, &[Rect::new(0, 0, 1000, 1000)]).is_empty());
    }

    #[test]
    fn only_what_can_be_seen_is_drawn() {
        let fake = Fake::default();
        fake.window(1, "Budget", &[("button", "View", &[Do::Press])]);
        let control = fake.state().nodes[&1][0].control.clone();
        let wanted = Wanted { shared: vec![Handle::Window(1)], marks: vec![(control.clone(), "Click View".into())], cursor: Some(control), agent: "linus".into() };
        let (drawn, marked) = pieces(&fake, &wanted);
        assert_eq!(drawn.len(), 4 + 4 + 1 + 2);
        assert_eq!(marked.len(), 1);
        fake.state().windows[0].visible = false;
        fake.state().can_place = false;
        assert!(pieces(&fake, &wanted).0.is_empty());
    }
}
