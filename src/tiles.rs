//! Where the parts of the Home page go.
use crate::model::Part;
use serde::{Deserialize, Serialize};

/// How much of the window's width a part takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Size {
    Third,
    Half,
    TwoThirds,
    #[default]
    Full,
}

impl Size {
    pub const ALL: [Size; 4] = [Size::Third, Size::Half, Size::TwoThirds, Size::Full];
    pub fn label(self) -> &'static str {
        ["1/3", "1/2", "2/3", "Full"][self as usize]
    }
    pub fn hint(self) -> &'static str {
        ["A third of the width", "Half the width", "Two thirds of the width", "The whole width"][self as usize]
    }
    fn sixths(self) -> u32 {
        [2, 3, 4, 6][self as usize]
    }
}

/// Space between parts.
pub const GAP: f32 = 8.0;

/// The narrowest a part can be and still work.
fn narrowest(part: Part) -> f32 {
    if part == Part::Stage { 240.0 } else { 320.0 }
}

/// Fills rows from left to right. Each entry is a part's place in the list, where it
/// starts across the page and its width. Parts widen when the window is too narrow for them.
pub fn rows(parts: &[(Part, Size)], width: f32) -> Vec<Vec<(usize, f32, f32)>> {
    let across = |sixths: u32| (width + GAP) * sixths as f32 / 6.0;
    let mut rows: Vec<Vec<(usize, f32, f32)>> = vec![];
    let mut used = 6;
    for (i, &(part, size)) in parts.iter().enumerate() {
        let sixths = Size::ALL.iter().map(|s| s.sixths()).filter(|&s| s >= size.sixths());
        let sixths = sixths.into_iter().find(|&s| across(s) - GAP >= narrowest(part)).unwrap_or(6);
        if used + sixths > 6 {
            rows.push(vec![]);
            used = 0;
        }
        rows.last_mut().unwrap().push((i, across(used), across(sixths) - GAP));
        used += sixths;
    }
    rows
}

/// The shortest a row is made before the page scrolls instead.
const SHORTEST: f32 = 104.0;

/// Makes rows fit in `tall` by shortening the tallest first. What no longer fits in a
/// part scrolls inside it. Any height left over goes to the row at `spare`.
pub fn fit(heights: &mut [f32], tall: f32, spare: Option<usize>) {
    let tall = tall - GAP * heights.len().saturating_sub(1) as f32;
    let (mut low, mut high) = (SHORTEST, heights.iter().copied().fold(SHORTEST, f32::max));
    let total = |most: f32| heights.iter().map(|h| h.min(most)).sum::<f32>();
    if total(high) > tall {
        for _ in 0..20 {
            let most = (low + high) / 2.0;
            if total(most) > tall { high = most } else { low = most }
        }
        heights.iter_mut().for_each(|h| *h = h.min(low));
    }
    if let Some(i) = spare {
        heights[i] += (tall - heights.iter().sum::<f32>()).max(0.0);
    }
}

/// Where in the list something dropped at `x`, `y` belongs. Each row is its bottom edge,
/// then the place in the list and the middle of every part in it.
pub fn drop_place(rows: &[(f32, Vec<(usize, f32)>)], x: f32, y: f32) -> usize {
    let Some((_, row)) = rows.iter().find(|r| y < r.0 + GAP / 2.0).or(rows.last()) else { return 0 };
    row.iter().find(|p| x < p.1).map_or_else(|| row.last().map_or(0, |p| p.0 + 1), |p| p.0)
}

/// Moves one from its place to just before `to`.
pub fn shift<T>(list: &mut Vec<T>, from: usize, to: usize) {
    let one = list.remove(from);
    list.insert(if to > from { to - 1 } else { to }.min(list.len()), one);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heights_fit_the_window() {
        let fitted = |h: &[f32], tall, spare| {
            let mut h = h.to_vec();
            fit(&mut h, tall, spare);
            h.iter().map(|h| h.round()).collect::<Vec<_>>()
        };
        // Room to spare goes to the lights.
        assert_eq!(fitted(&[110.0, 200.0], 608.0, Some(0)), [400.0, 200.0]);
        assert_eq!(fitted(&[110.0, 200.0], 608.0, None), [110.0, 200.0]);
        // The tallest gives way first, and short ones keep their height.
        assert_eq!(fitted(&[110.0, 500.0, 60.0], 486.0, Some(0)), [110.0, 300.0, 60.0]);
        // Never too short to use, even when that means scrolling the page.
        assert_eq!(fitted(&[300.0, 300.0, 300.0], 200.0, None), [104.0, 104.0, 104.0]);
        assert!(fitted(&[], 200.0, None).is_empty());
    }

    #[test]
    fn rows_fill_the_width_and_never_overrun() {
        let parts = [(Part::Stage, Size::Full), (Part::Music, Size::Half), (Part::Effects, Size::Half), (Part::Dj, Size::TwoThirds), (Part::Tags, Size::Third), (Part::Colours, Size::Half)];
        let shape = |w| rows(&parts, w).iter().map(|r| r.len()).collect::<Vec<_>>();
        assert_eq!(shape(1012.0), [1, 2, 2, 1]);
        // A third is too narrow for buttons in the smallest window, so it moves down.
        assert_eq!(shape(772.0), [1, 2, 1, 2]);
        assert_eq!(shape(400.0), [1; 6]);
        for width in [300.0, 772.0, 1012.0, 1872.0, 3800.0] {
            for row in rows(&parts, width) {
                let mut end = -GAP;
                for (i, x, w) in row {
                    assert!((x - end - GAP).abs() < 0.01, "side by side with one gap");
                    assert!(w >= narrowest(parts[i].0).min(width) - 0.01, "{:?} is only {w}", parts[i].0);
                    end = x + w;
                }
                assert!(end <= width + 0.01);
            }
        }
    }

    #[test]
    fn dropping_puts_a_part_where_it_was_let_go() {
        // One wide part, then two side by side.
        let places = [(100.0, vec![(0, 500.0)]), (212.0, vec![(1, 250.0), (2, 750.0)])];
        let at = |x, y| drop_place(&places, x, y);
        assert_eq!([at(10.0, -50.0), at(900.0, 50.0), at(10.0, 150.0), at(500.0, 150.0), at(900.0, 150.0), at(900.0, 999.0)], [0, 1, 1, 2, 3, 3]);
        assert_eq!(drop_place(&[], 1.0, 1.0), 0);
        let moved = |from, to| {
            let mut l = vec!['a', 'b', 'c'];
            shift(&mut l, from, to);
            l.into_iter().collect::<String>()
        };
        assert_eq!([moved(0, 3), moved(0, 2), moved(2, 0), moved(1, 1), moved(1, 2)], ["bca", "bac", "cab", "abc", "abc"]);
    }
}
